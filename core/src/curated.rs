//! "OneClient Curated": the list of mods that the OneClient community publishes in a public repository.
//!
//! This is a list of recommendations and nothing more. Only names, categories and project references are read.
//! Files always come from the mod's own project on Modrinth, and artwork, configs and code of OneClient are
//! never fetched. NorthstarClient is not affiliated with OneClient or Polyfrost.
use crate::content::ContentKind;
use crate::error::{Error, Result};
use crate::jobs::{JobCtx, parallel};
use crate::modrinth::{DepKind, Modrinth, Project};
use crate::net::{Http, Service};
use crate::paths::{Paths, now_unix, read_json, write_json};
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Mutex;

pub const REPO: &str = "Polyfrost/DataStorageV2";
pub const REPO_URL: &str = "https://github.com/Polyfrost/DataStorageV2/tree/main/data/oneclient/bundles";
/// The parts that turn a game into OneClient: PolyPlus (its friends menu, cosmetics and badge) and the mod with
/// its title screen. The list is here for ordinary mods, so these two are left out. No other entry needs them.
const OWN: [&str; 2] = ["Iw9mZi4a", "tk06RdIN"];
/// OneConfig, OneClient's settings menu. Many mods of the same makers can't run without it.
const MENU: &str = "AibBIVmj";
/// Raised when more is read from each file, so that copies on disk are read again.
const FORMAT: u32 = 2;
const ROOT: &str = "data/oneclient/bundles/.mrpacks/";
const MAX_AGE: i64 = 24 * 3600;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    pub categories: Vec<String>,
    pub kind: ContentKind,
    /// `client`, `server` or `both`, as stated by the list.
    pub side: String,
    /// Libraries that the list keeps out of sight. They are installed as dependencies when needed.
    pub hidden: bool,
    pub modrinth: Option<String>,
    /// The Modrinth version the list names.
    pub version: Option<String>,
    /// It needs OneClient's settings menu, which is then installed too. Filled in by `load_with_projects`.
    #[serde(skip)]
    pub menu: bool,
    /// Repository and release tag, for projects that are only published on GitHub.
    pub github: Option<(String, String)>,
    pub description: Option<String>,
    pub authors: Option<String>,
    pub file_name: String,
}
impl Entry {
    /// The project's own page. Only Modrinth and GitHub addresses are ever produced.
    pub fn page(&self) -> Option<String> {
        match (&self.modrinth, &self.github) { (Some(m), _) => Some(format!("https://modrinth.com/project/{m}")), (_, Some((r, t))) => Some(format!("https://github.com/{r}/releases/tag/{}", enc(t))), _ => None }
    }
}

#[derive(Clone, Debug)]
pub struct Listing {
    pub game: String,
    pub entries: Vec<Entry>,
    /// Minecraft versions the list covers.
    pub games: Vec<String>,
    /// When NorthstarClient last looked at the list.
    pub refreshed: i64,
    /// When its publisher last changed it (ISO date).
    pub changed: String,
    /// Why the copy on disk was used instead of a fresh one.
    pub stale: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Cache { format: u32, refreshed: i64, commit: String, changed: String, tree: Vec<(String, String)>, entries: BTreeMap<String, Entry> }

#[derive(Deserialize)]
struct Commit { sha: String, commit: CommitInfo }
#[derive(Deserialize)]
struct CommitInfo { committer: Committer }
#[derive(Deserialize)]
struct Committer { date: String }
#[derive(Deserialize)]
struct Tree { tree: Vec<Node>, #[serde(default)] truncated: bool }
#[derive(Deserialize)]
struct Node { path: String, sha: String, #[serde(rename = "type")] kind: String }

fn enc(s: &str) -> String { url::form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>().replace('+', "%20") }
fn is_sha(s: &str) -> bool { s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()) }

pub fn cache_file(paths: &Paths) -> std::path::PathBuf { paths.cache().join("curated.json") }

/// The list for one Minecraft version. Unchanged files are taken from disk, so a refresh is usually two requests.
pub fn load(http: &Http, paths: &Paths, game: &str, force: bool, ctx: &JobCtx) -> Result<Listing> {
    if !Service::CuratedList.enabled(&http.privacy()) { return Err(Error::Setup("The OneClient curated list is switched off in Settings › Privacy".into())); }
    let file = cache_file(paths);
    let mut c: Cache = read_json(&file).unwrap_or_default();
    if c.format != FORMAT { c.entries.clear(); c.format = FORMAT; }
    let mut stale = None;
    if force || c.tree.is_empty() || now_unix() - c.refreshed > MAX_AGE {
        match refresh(http, &mut c, ctx) {
            Ok(()) => {}
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(e) if c.tree.is_empty() => return Err(e),
            Err(e) => stale = Some(e.to_string()),
        }
    }
    let prefix = format!("{ROOT}{game}-fabric/");
    let mine: Vec<(String, String)> = c.tree.iter().filter(|(p, _)| p.starts_with(&prefix)).cloned().collect();
    let mut missing: Vec<&(String, String)> = mine.iter().filter(|(_, s)| !c.entries.contains_key(s)).collect();
    // The same file under two categories is fetched once.
    missing.sort_by(|a, b| a.1.cmp(&b.1));
    missing.dedup_by(|a, b| a.1 == b.1);
    let got: Mutex<HashMap<String, Entry>> = Mutex::default();
    let res = parallel(ctx, &missing, 8, |(path, sha)| {
        let url = format!("https://raw.githubusercontent.com/{REPO}/{}/{}", c.commit, path.split('/').map(enc).collect::<Vec<_>>().join("/"));
        let b = http.get_bytes(Service::CuratedList, &url, 64 << 10, &ctx.cancel)?;
        if git_sha(&b) != *sha { return Err(Error::Integrity(format!("{path} does not match the checksum in the repository"))); }
        // One odd file should not hide the rest of the list.
        if let Some(e) = parse(path, &String::from_utf8_lossy(&b)) { got.lock().unwrap_or_else(|e| e.into_inner()).insert(sha.clone(), e); }
        Ok(())
    });
    c.entries.extend(got.into_inner().unwrap_or_else(|e| e.into_inner()));
    c.entries.retain(|s, _| c.tree.iter().any(|t| &t.1 == s));
    write_json(&file, &c)?;
    match res { Err(Error::Cancelled) => return Err(Error::Cancelled), Err(e) if mine.iter().all(|(_, s)| !c.entries.contains_key(s)) => return Err(e), Err(e) => { stale.get_or_insert(e.to_string()); } Ok(()) => {} }

    let mut entries: Vec<Entry> = vec![];
    for (path, sha) in &mine {
        // Identical files share a checksum, so category and kind come from the path.
        let (Some(mut e), Some((category, kind))) = (c.entries.get(sha).cloned(), place(path)) else { continue };
        if e.modrinth.as_deref().is_some_and(|m| OWN.contains(&m)) { continue; }
        (e.categories, e.kind) = (vec![category], kind);
        // The same project can be listed under several categories.
        match entries.iter_mut().find(|x| x.modrinth.is_some() && x.modrinth == e.modrinth || x.name == e.name) {
            Some(x) => { for k in &e.categories { if !x.categories.contains(k) { x.categories.push(k.clone()); } } x.categories.sort(); x.hidden &= e.hidden; }
            None => entries.push(e),
        }
    }
    entries.sort_by_key(|e| e.name.to_lowercase());
    let mut games: Vec<String> = c.tree.iter().filter_map(|(p, _)| p.strip_prefix(ROOT)?.split('/').next()?.strip_suffix("-fabric").map(str::to_owned)).collect();
    games.sort_by_key(|g| std::cmp::Reverse(g.split('.').map(|n| n.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>()));
    games.dedup();
    Ok(Listing { game: game.into(), entries, games, refreshed: c.refreshed, changed: c.changed.chars().take(10).collect(), stale })
}

/// The list together with what Modrinth says about its projects. The text is set when that part is missing.
pub fn load_with_projects(http: &Http, paths: &Paths, game: &str, force: bool, ctx: &JobCtx) -> Result<(Listing, HashMap<String, Project>, Option<String>)> {
    let mut list = load(http, paths, game, force, ctx)?;
    let m = Modrinth { http, cancel: &ctx.cancel };
    let ids: Vec<String> = list.entries.iter().filter(|e| !e.hidden).filter_map(|e| e.modrinth.clone()).collect();
    let got = ids.chunks(100).try_fold(HashMap::new(), |mut all, c| {
        let ps = m.projects(c)?;
        // Names of owners are nice to have; the list works without them.
        let owners = m.owners(&ps.iter().map(|p| p.team.clone()).filter(|t| !t.is_empty()).collect::<Vec<_>>()).unwrap_or_default();
        for mut p in ps { p.author = owners.get(&p.team).cloned().unwrap_or_default(); all.insert(p.id.clone(), p); }
        Ok::<_, Error>(all)
    });
    let shown = |e: &Entry| !e.hidden && e.kind == ContentKind::Mod;
    let pinned: Vec<String> = list.entries.iter().filter(|e| shown(e)).filter_map(|e| e.version.clone()).collect();
    let need = pinned.chunks(100).try_fold(HashSet::new(), |mut all, c| {
        all.extend(m.releases(c)?.into_iter().filter(|v| v.dependencies.iter().any(|d| d.dependency_type == DepKind::Required && d.project_id.as_deref() == Some(MENU))).map(|v| v.project_id));
        Ok::<_, Error>(all)
    });
    if let Ok(need) = &need { for e in list.entries.iter_mut().filter(|e| shown(e)) { e.menu = e.modrinth.as_ref().is_some_and(|id| need.contains(id)); } }
    let note = got.as_ref().err().or(need.as_ref().err()).map(|e| e.to_string());
    Ok((list, got.unwrap_or_default(), note))
}

fn refresh(http: &Http, c: &mut Cache, ctx: &JobCtx) -> Result<()> {
    let k: Vec<Commit> = http.get_json(Service::CuratedList, &format!("https://api.github.com/repos/{REPO}/commits?path=data%2Foneclient%2Fbundles&per_page=1"), &ctx.cancel)?;
    let k = k.into_iter().next().filter(|k| is_sha(&k.sha)).ok_or_else(|| Error::invalid("The curated list is no longer where it used to be"))?;
    if k.sha != c.commit || c.tree.is_empty() {
        let t: Tree = http.get_json(Service::CuratedList, &format!("https://api.github.com/repos/{REPO}/git/trees/{}?recursive=1", k.sha), &ctx.cancel)?;
        let tree: Vec<_> = t.tree.into_iter().filter(|n| n.kind == "blob" && n.path.starts_with(ROOT) && n.path.ends_with(".pw.toml") && is_sha(&n.sha) && !n.path.contains("..")).map(|n| (n.path, n.sha)).collect();
        if tree.is_empty() || t.truncated { return Err(Error::invalid("The curated list could not be read completely")); }
        (c.commit, c.changed, c.tree) = (k.sha, k.commit.committer.date, tree);
    }
    c.refreshed = now_unix();
    Ok(())
}
fn git_sha(b: &[u8]) -> String {
    let mut h = Sha1::new();
    h.update(format!("blob {}\0", b.len()));
    h.update(b);
    hex::encode(h.finalize())
}

/// `…/<game>-fabric/<Category>/<folder>/<name>.pw.toml`
fn place(path: &str) -> Option<(String, ContentKind)> {
    let seg: Vec<&str> = path.strip_prefix(ROOT)?.split('/').collect();
    let [_, category, folder, _] = seg[..] else { return None };
    Some((crate::archive::clean(category), match folder { "mods" => ContentKind::Mod, "resourcepacks" => ContentKind::ResourcePack, "shaderpacks" => ContentKind::Shader, _ => return None }))
}
fn parse(path: &str, text: &str) -> Option<Entry> {
    let (category, kind) = place(path)?;
    let d: toml_edit::DocumentMut = text.parse().ok()?;
    let s = |t: &toml_edit::Item, k: &str| t.get(k).and_then(|v| v.as_str()).map(crate::archive::clean).filter(|s| !s.is_empty());
    if d.get("enabled").and_then(|v| v.as_bool()) == Some(false) { return None; }
    let root = d.as_item();
    let over = d.get("overrides").cloned().unwrap_or_default();
    let update = d.get("update").cloned().unwrap_or_default();
    let id = |v: &String| v.len() <= 32 && v.bytes().all(|b| b.is_ascii_alphanumeric());
    let modrinth = update.get("modrinth").and_then(|m| s(m, "mod-id")).filter(id);
    let version = update.get("modrinth").and_then(|m| s(m, "version")).filter(id);
    let repo = |r: &String| r.split('/').count() == 2 && r.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_./".contains(&b)) && !r.contains("..");
    let github = update.get("github").and_then(|g| Some((s(g, "slug").filter(repo)?, s(g, "tag")?)));
    let authors = over.get("authors").and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|v| v.as_str().map(crate::archive::clean)).collect::<Vec<_>>().join(", ")).or_else(|| s(&over, "authors")).filter(|a| !a.is_empty());
    Some(Entry { name: s(&over, "name").or_else(|| s(root, "name"))?, categories: vec![category], kind, side: s(root, "side").unwrap_or_default(), hidden: d.get("hidden").and_then(|v| v.as_bool()).unwrap_or(false), modrinth, version, menu: false, github, description: s(&over, "description"), authors, file_name: s(root, "filename").unwrap_or_default() })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manifests_are_read_defensively() {
        let p = format!("{ROOT}26.4-fabric/Utility/mods/x.pw.toml");
        let e = parse(&p, "name = \"Zoomer\"\nfilename=\"z.jar\"\nside=\"client\"\nhidden=false\n[overrides]\nauthors=[\"A\",\"B\"]\n[update.modrinth]\nmod-id=\"w7ThoJFB\"\nversion=\"4zz5dAAC\"").unwrap();
        assert_eq!(e.version.as_deref(), Some("4zz5dAAC"));
        assert_eq!((e.name.as_str(), e.authors.as_deref(), e.page().as_deref()), ("Zoomer", Some("A, B"), Some("https://modrinth.com/project/w7ThoJFB")));
        let g = parse(&p, "name=\"G\"\n[update.github]\nslug=\"someone/thing\"\ntag=\"v1 b\"").unwrap();
        assert_eq!(g.page().as_deref(), Some("https://github.com/someone/thing/releases/tag/v1%20b"));
        assert_eq!(parse(&p, "name=\"G\"\n[update.github]\nslug=\"a/../../b\"\ntag=\"v\"").unwrap().page(), None);
        assert!(parse(&p, "name=\"Off\"\nenabled=false").is_none() && parse(&p, "not toml [").is_none() && parse("elsewhere/x.pw.toml", "name=\"a\"").is_none());
        // `git hash-object` of "hello\n"
        assert_eq!(git_sha(b"hello\n"), "ce013625030ba8dba906f756967f9e9ca394464a");
    }
}
