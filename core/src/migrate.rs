//! Brings instances from other launchers over: mods, configs, options, packs, worlds and settings. Everything is copied.
//! The other launcher's files are only read, and its accounts are never looked at.
use crate::archive::{self, Limits};
use crate::content::{self, ContentItem, ContentKind, Source};
use crate::error::{Error, Result};
use crate::guard::{self, Level};
use crate::jobs::{JobCtx, parallel};
use crate::loaders::{self, Loader, LoaderKind};
use crate::modrinth::{DepKind, Modrinth};
use crate::net::{Http, hash_file};
use crate::paths::{Paths, check_file_name, now_unix, read_json, write_json};
use crate::profile::{self, Profile};
use crate::sqlite;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use uuid::Uuid;

/// An instance of another launcher.
#[derive(Clone, Debug, Default)]
pub struct Found {
    /// Name of the launcher.
    pub from: String,
    pub name: String,
    /// Its game folder.
    pub dir: PathBuf,
    /// A folder it shares with other instances. Files in `dir` win.
    pub shared: Option<PathBuf>,
    /// Where its mods are, when that is not the `mods` folder in `dir`.
    pub mods_dir: Option<PathBuf>,
    pub game: String,
    /// The version may be empty when the other launcher picks one at every start.
    pub loader: Loader,
    pub memory_mb: Option<u32>,
    pub window: Option<(u32, u32)>,
    pub fullscreen: bool,
    pub jvm_args: String,
    pub mods: usize,
    pub sizes: Sizes,
    /// Why it can't be brought over.
    pub problem: Option<String>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sizes { pub main: u64, pub worlds: u64, pub screenshots: u64, pub land: u64 }
#[derive(Clone, Copy, Debug)]
pub struct Bring { pub worlds: bool, pub screenshots: bool, /// Distant land that Voxy or Distant Horizons saved.
    pub land: bool }
impl Default for Bring { fn default() -> Self { Bring { worlds: true, screenshots: true, land: true } } }
impl Found {
    pub fn size(&self, o: Bring) -> u64 { self.sizes.main + if o.worlds { self.sizes.worlds } else { 0 } + if o.screenshots { self.sizes.screenshots } else { 0 } + if o.land { self.sizes.land } else { 0 } }
    fn needs(mut self, loader: &str) -> Self { self.problem = Some(format!("It needs {loader}, which NorthstarClient does not support")); self }
    /// Set the loader from the name another launcher uses for it.
    fn with(mut self, loader: &str, version: &str) -> Self {
        let kind = match loader.to_ascii_lowercase().as_str() { "" | "vanilla" | "none" => LoaderKind::Vanilla, "fabric" => LoaderKind::Fabric, "quilt" => LoaderKind::Quilt, "neoforge" => return self.needs("NeoForge"), "forge" => return self.needs("Forge"), o => { let o = archive::clean(o); return self.needs(&o) } };
        self.loader = Loader { kind, version: if kind == LoaderKind::Vanilla { String::new() } else { version.into() } };
        self
    }
    fn java(mut self, line: &str) -> Self { let (m, l) = java_line(line); self.memory_mb = m.or(self.memory_mb); self.jvm_args = l; self }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Part { Main, Worlds, Screenshots, Land }
/// Which part of an instance a file belongs to. `None`: logs, caches, files of the other launcher and sign-in data stay behind.
fn part(rel: &str, launcher_folder: bool) -> Option<Part> {
    let l = rel.to_ascii_lowercase();
    let (top, inside) = l.split_once('/').map_or((l.as_str(), false), |(t, _)| (t, true));
    let last = l.rsplit('/').next().unwrap_or("");
    if last == "session.lock" || last.contains("accounts") && last.ends_with(".json") || last.starts_with("launcher_") { return None; }
    // Mods with a browser or an account of their own keep the sign-in here.
    if last.starts_with("cookie") && last.contains(".db") || l.split('/').rev().skip(1).any(|d| d == "accounts") { return None; }
    if inside {
        match top { "saves" | "backups" => return Some(Part::Worlds), "screenshots" => return Some(Part::Screenshots), ".voxy" | "distant_horizons_server_data" => return Some(Part::Land), _ => {} }
        if matches!(top, "logs" | "crash-reports" | ".fabric" | ".quilt" | ".cache" | ".mixin.out" | "debug" | "downloads" | "server-resource-packs" | ".oneclient" | ".ichor" | "game-versions" | "jfr") { return None; }
    } else if last.ends_with(".log") || last.ends_with(".class") || last.starts_with("hs_err") || matches!(last, ".instance.json" | ".oneclient-mods.json" | ".oneclient-global.json" | "minecraftinstance.json" | "instance.json" | "instance.cfg" | "allowed_symlinks.txt" | "base-modpack.mrpack" | "optionslc.txt") { return None; }
    // The official launcher keeps the game itself in the same folder, so there only known things are taken.
    let known = if inside { matches!(top, "mods" | "config" | "defaultconfigs" | "resourcepacks" | "shaderpacks" | "datapacks" | "data" | "schematics" | "journeymap" | "essential" | "replay_recordings") || top.starts_with("xaero") } else { matches!(last, "options.txt" | "servers.dat" | "hotbar.nbt" | "command_history.txt" | "optionsof.txt" | "optionsshaders.txt") };
    (!launcher_folder || known).then_some(Part::Main)
}
fn is_launcher_folder(d: &Path) -> bool { d.join("versions").is_dir() && d.join("libraries").is_dir() }

struct Item { from: PathBuf, rel: String, size: u64, part: Part }
/// Everything that would be copied, without following links.
fn files(f: &Found) -> Vec<Item> {
    fn walk(d: &Path, rel: &str, official: bool, out: &mut BTreeMap<String, Item>) {
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            let Ok(t) = e.file_type() else { continue };
            let rel = if rel.is_empty() { e.file_name().to_string_lossy().into_owned() } else { format!("{rel}/{}", e.file_name().to_string_lossy()) };
            if t.is_dir() { if part(&format!("{rel}/x"), official).is_some() { walk(&e.path(), &rel, official, out); } }
            else if t.is_file() { if let Some(part) = part(&rel, official) { out.insert(rel.to_lowercase(), Item { from: e.path(), size: e.metadata().map(|m| m.len()).unwrap_or(0), rel, part }); } }
        }
    }
    let mut out = BTreeMap::new();
    if let Some(s) = &f.shared { walk(s, "", f.from == LUNAR && is_launcher_folder(s), &mut out); out.retain(|k, _| !k.starts_with("mods/")); }
    walk(&f.dir, "", is_launcher_folder(&f.dir), &mut out);
    if let Some(m) = &f.mods_dir { out.retain(|k, _| !k.starts_with("mods/")); walk(m, "mods", false, &mut out); }
    if f.from == LUNAR { out = lunar_mods(out, f); }
    // OneClient's own name for the worlds folder.
    let mut v: Vec<Item> = out.into_values().collect();
    if f.from == ONE && !f.dir.join("saves").is_dir() { for i in &mut v { if let Some(r) = i.rel.strip_prefix("worlds/") { i.rel = format!("saves/{r}"); i.part = Part::Worlds; } } }
    v
}
fn measure(mut f: Found) -> Found {
    for i in files(&f) {
        *match i.part { Part::Main => &mut f.sizes.main, Part::Worlds => &mut f.sizes.worlds, Part::Screenshots => &mut f.sizes.screenshots, Part::Land => &mut f.sizes.land } += i.size;
        if i.rel.to_ascii_lowercase().strip_prefix("mods/").is_some_and(|n| !n.contains('/') && n.ends_with(".jar")) { f.mods += 1; }
    }
    f
}

const ONE: &str = "OneClient";
const LUNAR: &str = "Lunar Client";
/// Every instance of the launchers that NorthstarClient knows, below the roaming app data folder.
pub fn find(appdata: &Path) -> Vec<Found> {
    let mut v = modrinth(&appdata.join("ModrinthApp"));
    for n in ["PrismLauncher", "PolyMC", "MultiMC"] { v.extend(prism(&appdata.join(n), if n == "PrismLauncher" { "Prism Launcher" } else { n })); }
    v.extend(oneclient(&appdata.join("Polyfrost").join("OneClient")));
    v.extend(atlauncher(&appdata.join("ATLauncher")));
    // Lunar Client keeps its files in the user's own folder, two levels above.
    if let Some(home) = appdata.ancestors().nth(2) { v.extend(lunar(&home.join(".lunarclient"))); }
    v.extend(official(&appdata.join(".minecraft")));
    finish(v)
}
fn finish(v: Vec<Found>) -> Vec<Found> {
    let slots: Vec<Mutex<Option<Found>>> = v.into_iter().map(|f| Mutex::new(Some(f))).collect();
    let _ = parallel(&JobCtx::default(), &slots, 4, |s| { let mut s = s.lock().unwrap_or_else(|e| e.into_inner()); if let Some(f) = s.take() { *s = Some(measure(f)); } Ok(()) });
    let mut v: Vec<Found> = slots.into_iter().filter_map(|s| s.into_inner().unwrap_or_else(|e| e.into_inner())).collect();
    for f in &mut v {
        f.name = archive::clean(&f.name).chars().take(60).collect::<String>().trim().to_owned();
        if f.name.is_empty() { f.name = f.from.clone(); }
        if f.problem.is_none() && (f.game.is_empty() || check_file_name(&f.game).is_err()) { f.problem = Some("Its Minecraft version could not be read".into()); }
    }
    // OneClient lists a cluster for every version, used or not.
    v.retain(|f| f.mods > 0 || (f.shared.is_none() || f.from == LUNAR) && f.sizes.main + f.sizes.worlds > 0);
    v.sort_by_key(|f| f.problem.is_some());
    v
}

/// An instance folder, or a folder full of them, that the player picked.
pub fn look(paths: &Paths, dir: &Path) -> Result<Vec<Found>> {
    if dir.parent().is_none() { return Err(Error::invalid("Choose the folder of one instance, not a whole drive")); }
    if dir.starts_with(&paths.root) { return Err(Error::invalid("That is NorthstarClient's own folder")); }
    // Lunar Client's logs don't name the version, but its list does.
    let mut v: Vec<Found> = dir.ancestors().find(|d| d.join(LUNAR_LIST).is_file()).map(lunar).unwrap_or_default().into_iter().filter(|f| f.dir.starts_with(dir) || dir.starts_with(&f.dir)).collect();
    if v.is_empty() { v.extend(one(dir)); }
    if v.is_empty() { for sub in ["", "instances", "Instances", "profiles"] { v = folders(&dir.join(sub)).iter().filter_map(|d| one(d)).collect(); if !v.is_empty() { break; } } }
    let v = finish(v);
    if v.is_empty() { return Err(Error::invalid("No Minecraft instance was found there. Choose the folder that contains “mods” and “options.txt”")); }
    Ok(v)
}
fn one(dir: &Path) -> Option<Found> {
    if dir.join("mmc-pack.json").is_file() { return mmc(dir, "Folder"); }
    if is_launcher_folder(dir) { return official(dir).into_iter().next(); }
    if !["mods", "saves", "config", "options.txt"].iter().any(|n| dir.join(n).exists()) { return None; }
    let f = Found { from: "Folder".into(), name: name_of(dir), dir: dir.into(), ..Default::default() };
    if let Some(v) = read(&dir.join(".instance.json")) { return Some(cluster(f, &v)); }
    Some(from_log(f))
}
fn name_of(d: &Path) -> String { d.file_name().unwrap_or_default().to_string_lossy().into_owned() }
fn folders(d: &Path) -> Vec<PathBuf> { let mut v: Vec<_> = fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect(); v.sort(); v }
fn read(f: &Path) -> Option<Value> { if fs::metadata(f).ok()?.len() > 32 << 20 { return None; } read_json(f).ok() }
fn text(v: &Value) -> String { v.as_str().unwrap_or("").to_owned() }
fn number(v: &Value) -> Option<u32> { v.as_u64().and_then(|n| u32::try_from(n).ok()).filter(|n| *n > 0) }

/// The game writes its version and loader to the start of every log.
fn from_log(mut f: Found) -> Found {
    use std::io::Read;
    let mut b = vec![];
    if let Ok(l) = fs::File::open(f.dir.join("logs").join("latest.log")) { let _ = l.take(256 << 10).read_to_end(&mut b); }
    let t = String::from_utf8_lossy(&b);
    for l in t.lines() {
        if let Some((game, rest)) = l.split_once("Loading Minecraft ").and_then(|x| x.1.split_once(" with ")) {
            let mut w = rest.split_whitespace();
            let (kind, _, version) = (w.next().unwrap_or(""), w.next(), w.next().unwrap_or(""));
            f.game = game.trim().into();
            return f.with(kind, version);
        }
        if l.contains("ModLauncher running") { return f.needs(if l.to_ascii_lowercase().contains("neoforge") { "NeoForge" } else { "Forge" }); }
    }
    f.problem = Some("Its Minecraft version could not be found out. Start it once in its own launcher, close it, and look again".into());
    f
}

fn modrinth(root: &Path) -> Vec<Found> {
    let db = root.join("app.db");
    if !db.is_file() { return vec![]; }
    let get = |sql: &str| sqlite::rows(&db, sql).unwrap_or_default();
    let set = get("select mc_memory_max, custom_dir from settings").into_iter().next().unwrap_or_default();
    let memory = set.first().cloned().flatten().and_then(|m| m.parse().ok());
    let home = set.get(1).cloned().flatten().filter(|d| !d.is_empty()).map(PathBuf::from).unwrap_or_else(|| root.into()).join("profiles");
    let args = |v: &Value| v.as_array().map(|a| a.iter().filter_map(|x| x.as_str()).map(|x| if x.contains(' ') { format!("\"{x}\"") } else { x.into() }).collect::<Vec<String>>().join(" ")).unwrap_or_default();
    let make = |r: &[Option<String>]| {
        let c = |n: usize| r.get(n).cloned().flatten().unwrap_or_default();
        // The path comes from a file that other programs can write to.
        check_file_name(&c(0)).ok()?;
        let dir = home.join(c(0));
        dir.is_dir().then(|| Found { from: "Modrinth App".into(), name: c(1), dir, game: c(2), memory_mb: memory, ..Default::default() }.with(&c(3), &c(4)))
    };
    let now = get("select i.path, i.name, s.game_version, s.loader, s.loader_version, i.id from instances i join instance_content_sets s on s.id = i.applied_content_set_id order by i.last_played desc");
    if !now.is_empty() {
        // Stored in SQLite's binary JSON, which an old Windows can't read. The settings are then left out.
        let own: HashMap<String, Value> = get("select instance_id, json(overrides) from instance_launch_overrides").into_iter().filter_map(|r| Some((r.first()?.clone()?, serde_json::from_str(r.get(1)?.as_deref()?).ok()?))).collect();
        return now.iter().filter_map(|r| {
            let f = make(r)?;
            let Some(v) = r.get(5).cloned().flatten().and_then(|id| own.get(&id)) else { return Some(f) };
            let mut f = f.java(&args(&v["extra_launch_args"]));
            f.memory_mb = number(&v["memory"]["maximum"]).or(f.memory_mb);
            f.fullscreen = v["force_fullscreen"].as_bool() == Some(true);
            f.window = number(&v["game_resolution"][0]).zip(number(&v["game_resolution"][1]));
            Some(f)
        }).collect();
    }
    // Before 2026, everything was in one table.
    get("select path, name, game_version, mod_loader, mod_loader_version, override_mc_memory_max, json(override_extra_launch_args), override_mc_force_fullscreen, override_mc_game_resolution_x, override_mc_game_resolution_y from profiles order by last_played desc").iter().filter_map(|r| {
        let c = |n: usize| r.get(n).cloned().flatten();
        let n = |i: usize| c(i).and_then(|x| x.parse::<u32>().ok()).filter(|x| *x > 0);
        let mut f = make(r)?.java(&args(&c(6).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()));
        f.memory_mb = n(5).or(f.memory_mb);
        f.fullscreen = n(7).is_some();
        f.window = n(8).zip(n(9));
        Some(f)
    }).collect()
}

/// `key=value` lines, as Prism Launcher and MultiMC write them.
fn ini(f: &Path) -> HashMap<String, String> { fs::read_to_string(f).unwrap_or_default().lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().to_owned(), v.trim().trim_matches('"').replace("\\\"", "\""))).collect() }
fn prism(root: &Path, from: &str) -> Vec<Found> {
    if !root.is_dir() { return vec![]; }
    let set = ["prismlauncher.cfg", "polymc.cfg", "multimc.cfg"].iter().map(|n| ini(&root.join(n))).find(|m| !m.is_empty()).unwrap_or_default();
    let memory = set.get("MaxMemAlloc").and_then(|m| m.parse().ok());
    let mut v: Vec<Found> = folders(&root.join(set.get("InstanceDir").map(String::as_str).filter(|d| !d.is_empty()).unwrap_or("instances"))).iter().filter_map(|d| mmc(d, from)).collect();
    for f in &mut v { f.memory_mb = f.memory_mb.or(memory); }
    v
}
fn mmc(dir: &Path, from: &str) -> Option<Found> {
    let pack = read(&dir.join("mmc-pack.json"))?;
    let game = ["minecraft", ".minecraft"].iter().map(|n| dir.join(n)).find(|d| d.is_dir())?;
    let cfg = ini(&dir.join("instance.cfg"));
    let part = |uid: &str| pack["components"].as_array().into_iter().flatten().find(|c| c["uid"] == uid).map(|c| text(&c["version"]));
    let on = |k: &str| cfg.get(k).is_some_and(|v| v == "true");
    let num = |k: &str| cfg.get(k).and_then(|v| v.parse::<u32>().ok());
    let mut f = Found { from: from.into(), name: cfg.get("name").cloned().unwrap_or_else(|| name_of(dir)), dir: game, game: part("net.minecraft").unwrap_or_default(), ..Default::default() };
    if on("OverrideJavaArgs") { f = f.java(cfg.get("JvmArgs").map_or("", String::as_str)); }
    if on("OverrideMemory") { f.memory_mb = num("MaxMemAlloc").or(f.memory_mb); }
    if on("OverrideWindow") { f.window = num("MinecraftWinWidth").zip(num("MinecraftWinHeight")); f.fullscreen = on("LaunchMaximized"); }
    for (uid, kind) in [("net.fabricmc.fabric-loader", "fabric"), ("org.quiltmc.quilt-loader", "quilt"), ("net.neoforged", "neoforge"), ("net.minecraftforge", "forge")] { if let Some(v) = part(uid) { return Some(f.with(kind, &v)); } }
    Some(f)
}

fn cluster(mut f: Found, v: &Value) -> Found {
    if let Some(n) = v["name"].as_str() { f.name = n.into(); }
    f.game = text(&v["mc_version"]);
    f.with(v["mc_loader"].as_str().unwrap_or(""), v["mc_loader_version"].as_str().unwrap_or(""))
}
fn oneclient(root: &Path) -> Vec<Found> {
    let memory: HashMap<String, u32> = sqlite::rows(&root.join("user_data.db"), "select c.folder_name, s.mem_max from clusters c join setting_profiles s on s.name = c.setting_profile_name where s.mem_max > 0").unwrap_or_default().into_iter().filter_map(|r| Some((r.first()?.clone()?, r.get(1)?.as_ref()?.parse().ok()?))).collect();
    folders(&root.join("clusters")).into_iter().filter_map(|d| {
        let v = read(&d.join(".instance.json"))?;
        let base = root.join(".minecraft");
        // Clusters without options of their own play in a common folder.
        let shared = (!d.join("options.txt").is_file() && base.is_dir()).then_some(base);
        Some(cluster(Found { from: ONE.into(), name: name_of(&d), memory_mb: memory.get(&name_of(&d)).copied(), shared, dir: d, ..Default::default() }, &v))
    }).collect()
}

fn atlauncher(root: &Path) -> Vec<Found> {
    folders(&root.join("instances")).into_iter().filter_map(|d| {
        let v = read(&d.join("instance.json"))?;
        let l = &v["launcher"];
        let f = Found { from: "ATLauncher".into(), name: l["name"].as_str().map(str::to_owned).unwrap_or_else(|| name_of(&d)), dir: d, game: text(&v["id"]), memory_mb: number(&l["maximumMemory"]), ..Default::default() };
        Some(f.java(l["javaArguments"].as_str().unwrap_or("")).with(l["loaderVersion"]["type"].as_str().unwrap_or(""), l["loaderVersion"]["version"].as_str().unwrap_or("")))
    }).collect()
}

const LUNAR_LIST: &str = "db/profiles.db";
/// Lunar Client's profiles. Its own features (HUD, cosmetics and so on) are part of the client and no files.
fn lunar(root: &Path) -> Vec<Found> {
    let get = |end: &str| sqlite::rows(&root.join(LUNAR_LIST), &format!("select path, name, game_version, loaders, loader_version, allocated_memory, game_resolution, game_directory, mods_directory, jvm_arguments, type from profiles {end}"));
    // Lists of older versions don't have these two columns.
    let list = get("where temporary_of is null order by last_played_at desc, created_at desc").or_else(|_| get("order by created_at desc")).unwrap_or_default();
    let common = read(&root.join("settings").join("launcher.json")).and_then(|v| v["settings"]["gameDirectory"].as_str().map(PathBuf::from));
    let folder = |p: Option<PathBuf>, not: &Path| p.filter(|p| p.is_absolute() && p.is_dir() && !p.to_string_lossy().trim_end_matches('\\').eq_ignore_ascii_case(&not.to_string_lossy()));
    list.iter().filter_map(|r| {
        let c = |n: usize| r.get(n).cloned().flatten().filter(|x| !x.is_empty());
        let json = |n: usize| c(n).and_then(|x| serde_json::from_str::<Value>(&x).ok()).unwrap_or_default();
        let path = c(0)?;
        check_file_name(&path).ok()?;
        let dir = root.join("profiles").join(path);
        if !dir.is_dir() { return None; }
        // Lunar's own profiles play in Minecraft's folder and keep only the mods for themselves.
        let own = c(10).as_deref() == Some("lunar");
        let shared = folder(c(7).map(PathBuf::from).or_else(|| common.clone().filter(|_| own)), &dir);
        let mods_dir = folder(c(8).map(PathBuf::from), &dir.join("mods"));
        let size = json(6);
        // “ichor” is Lunar's own loader, which is always there.
        let loaders = json(3);
        let kind = ["fabric", "quilt", "neoforge", "forge"].into_iter().find(|k| loaders.as_array().into_iter().flatten().any(|l| l == k)).unwrap_or("");
        let f = Found { from: LUNAR.into(), name: c(1).unwrap_or_default(), game: c(2).unwrap_or_default(), window: number(&size["width"]).zip(number(&size["height"])), shared, mods_dir, dir, ..Default::default() }.java(&c(9).unwrap_or_default());
        Some(Found { memory_mb: c(5).and_then(|m| m.parse().ok()).filter(|m| *m > 0).or(f.memory_mb), ..f }.with(kind, &c(4).unwrap_or_default()))
    }).collect()
}
/// Lunar sorts mods into folders such as `mods/fabric-1.21.11`; the game only looks into `mods`. `mods/dependencies`
/// has libraries that Lunar unpacked from the mods, which Fabric does by itself.
fn lunar_mods(all: BTreeMap<String, Item>, f: &Found) -> BTreeMap<String, Item> {
    let mine = format!("{}-{}", f.loader.kind.name(), f.game).to_lowercase();
    let mut out = BTreeMap::new();
    let (inside, rest): (Vec<_>, Vec<_>) = all.into_iter().partition(|(k, _)| k.strip_prefix("mods/").is_some_and(|k| k.contains('/')));
    out.extend(rest);
    for (k, mut i) in inside {
        let mut p = k.splitn(3, '/').skip(1);
        let (sub, _) = (p.next().unwrap_or(""), p.next());
        if sub == mine { i.rel = format!("mods/{}", i.rel.splitn(3, '/').nth(2).unwrap_or("")); out.entry(i.rel.to_lowercase()).or_insert(i); }
        else if sub != "dependencies" && !["fabric-", "quilt-", "forge-", "neoforge-"].iter().any(|l| sub.starts_with(l)) { out.insert(k, i); }
    }
    out
}

/// Mojang's launcher: one entry for each game folder, with the version that was played last there.
fn official(root: &Path) -> Vec<Found> {
    let Some(v) = read(&root.join("launcher_profiles.json")) else { return vec![] };
    let mut all: Vec<&Value> = v["profiles"].as_object().into_iter().flatten().map(|p| p.1).collect();
    all.sort_by_key(|p| std::cmp::Reverse(text(&p["lastUsed"])));
    let (mut seen, mut out) = (HashSet::new(), vec![]);
    for p in all {
        let dir = p["gameDir"].as_str().filter(|d| !d.is_empty()).map(PathBuf::from).unwrap_or_else(|| root.into());
        if !dir.is_absolute() || !dir.is_dir() || !seen.insert(dir.to_string_lossy().trim_end_matches('\\').to_lowercase()) { continue; }
        let id = text(&p["lastVersionId"]);
        let id = match id.as_str() { "latest-release" | "latest-snapshot" => read(&root.join("versions").join("version_manifest_v2.json")).map(|m| text(&m["latest"][id.trim_start_matches("latest-")])).unwrap_or_default(), _ => id };
        let name = p["name"].as_str().filter(|n| !n.is_empty()).unwrap_or("Minecraft Launcher").to_owned();
        let f = Found { from: "Minecraft Launcher".into(), name, dir, window: number(&p["resolution"]["width"]).zip(number(&p["resolution"]["height"])), ..Default::default() }.java(p["javaArgs"].as_str().unwrap_or(""));
        out.push(version_id(f, &id, root));
    }
    out
}
fn version_id(mut f: Found, id: &str, root: &Path) -> Found {
    for (k, pre) in [("fabric", "fabric-loader-"), ("quilt", "quilt-loader-")] {
        if let Some((l, g)) = id.strip_prefix(pre).and_then(|r| r.split_once('-')) { f.game = g.into(); return f.with(k, l); }
    }
    let l = id.to_ascii_lowercase();
    if l.contains("neoforge") { return f.needs("NeoForge"); }
    if l.contains("forge") { return f.needs("Forge"); }
    if check_file_name(id).is_ok() && read(&root.join("versions").join(id).join(format!("{id}.json"))).is_some_and(|v| v["inheritsFrom"].is_string()) { f.problem = Some(format!("It uses the changed version “{}”, which NorthstarClient can't start", archive::clean(id))); return f; }
    f.game = id.into();
    f
}

/// Takes the memory limit out of a line of Java arguments. NorthstarClient has its own setting for it.
fn java_line(line: &str) -> (Option<u32>, String) {
    let (mut memory, mut rest) = (None, vec![]);
    for a in line.split_whitespace() {
        if let Some(m) = a.strip_prefix("-Xmx") {
            let (n, unit) = m.split_at(m.trim_end_matches(|c: char| c.is_ascii_alphabetic()).len());
            memory = n.parse::<u32>().ok().and_then(|n| match unit.to_ascii_lowercase().as_str() { "g" => n.checked_mul(1024), "m" => Some(n), "k" => Some(n / 1024), _ => Some(n >> 20) }).filter(|n| *n > 0);
        } else if !a.starts_with("-Xms") { rest.push(a); }
    }
    (memory, rest.join(" "))
}

fn busy(e: &std::io::Error) -> bool { matches!(e.raw_os_error(), Some(32 | 33)) }
/// The game locks the world it has open.
fn playing(f: &Found) -> bool { std::iter::once(&f.dir).chain(&f.shared).flat_map(|d| folders(&d.join("saves"))).collect::<Vec<_>>().iter().any(|w| fs::read(w.join("session.lock")).is_err_and(|e| busy(&e))) }

/// Copy an instance into a new profile. Returns the profile and what the player should know about it.
pub fn bring(http: &Http, paths: &Paths, all: &[Profile], f: &Found, o: Bring, memory_mb: u32, ctx: &JobCtx) -> Result<(Profile, Vec<String>)> {
    if let Some(p) = &f.problem { return Err(Error::Invalid(p.clone())); }
    check_file_name(&f.game)?;
    if playing(f) { return Err(Error::Invalid(format!("Close Minecraft first. {} is open in {}", f.name, f.from))); }
    let mut notes = vec![];
    if f.from == LUNAR { notes.push("Lunar's own features, such as its HUD mods, cosmetics and built-in performance mods, are part of Lunar Client and can't be copied. Your own mods, settings and packs are here".into()); }
    let mut loader = f.loader.clone();
    if loader.kind != LoaderKind::Vanilla && !loader.version.starts_with(|c: char| c.is_ascii_digit()) {
        ctx.stage("Finding the loader version", 0, 0);
        let v = loaders::versions(http, loader.kind, &f.game, &ctx.cancel)?;
        loader.version = loaders::recommended(&v).ok_or_else(|| Error::invalid(format!("{} has no version for Minecraft {}", loader.kind.name(), f.game)))?.version.clone();
    }
    if !loader.version.is_empty() { check_file_name(&loader.version)?; }

    // The copy will behave like the original, so a fault that is there already should not look like one of the import.
    if fs::metadata(f.dir.join("logs/latest.log")).is_ok_and(|m| m.len() < 32 << 20) && fs::read(f.dir.join("logs/latest.log")).is_ok_and(|b| String::from_utf8_lossy(&b).contains("Incompatible mods found!")) {
        notes.push(format!("It did not start the last time in {} either, because some of its mods don't fit together. The first start will show which ones", f.from));
    }

    ctx.stage("Looking through the instance", 0, 0);
    let mut list = files(f);
    list.retain(|i| match i.part { Part::Main => true, Part::Worlds => o.worlds, Part::Screenshots => o.screenshots, Part::Land => o.land });
    // Cheat clients stay where they are. What only looks like one comes along switched off, so that the player can decide.
    let mods: Vec<usize> = (0..list.len()).filter(|n| { let r = list[*n].rel.to_ascii_lowercase(); r.starts_with("mods/") && (r.ends_with(".jar") || r.ends_with(".jar.disabled")) }).collect();
    ctx.stage("Looking for cheat clients", 0, mods.len() as u64);
    let odd = Mutex::new(HashMap::new());
    parallel(ctx, &mods, 4, |n| { if let Some(x) = guard::scan(&list[*n].from) { odd.lock().unwrap_or_else(|e| e.into_inner()).insert(*n, x); } ctx.add_item(); Ok(()) })?;
    let odd = odd.into_inner().unwrap_or_else(|e| e.into_inner());
    let allowed = if odd.is_empty() { vec![] } else { guard::allowed(paths) };
    let mut out = HashSet::new();
    for n in &mods {
        let Some(x) = odd.get(n) else { continue };
        let i = &mut list[*n];
        let name = i.rel.trim_start_matches("mods/").to_owned();
        if x.level == Level::Known { notes.push(format!("{name} was left out. It is a cheat client ({})", x.name)); out.insert(*n); }
        else if i.rel.to_ascii_lowercase().ends_with(".jar") && !hash_file(&i.from).is_ok_and(|h| allowed.iter().any(|a| a.sha512 == h.1.sha512)) { i.rel += ".disabled"; notes.push(format!("{name} is switched off, because it may be a cheat client. {}", x.why)); }
    }
    let list: Vec<Item> = list.into_iter().enumerate().filter(|(n, _)| !out.contains(n)).map(|x| x.1).collect();

    let total: u64 = list.iter().map(|i| i.size).sum();
    crate::install::need_space(&paths.root, total)?;
    let st = paths.new_staging()?;
    let (new, game) = (st.dir.join("new"), st.dir.join("new").join("game"));
    for d in ["mods", "config", "resourcepacks", "screenshots", "logs"] { fs::create_dir_all(game.join(d)).map_err(|e| Error::io("Could not create the profile", e))?; }
    for d in list.iter().filter_map(|i| i.rel.rsplit_once('/')).map(|x| x.0).collect::<HashSet<_>>() { fs::create_dir_all(game.join(d)).map_err(|e| Error::io("Could not create the profile", e))?; }
    ctx.stage("Copying files", total, list.len() as u64);
    parallel(ctx, &list, 4, |i| {
        match fs::copy(&i.from, game.join(&i.rel)) {
            Ok(_) => {}
            // Something that the other launcher tidied up in the meantime.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && !i.from.exists() => {}
            Err(e) if busy(&e) => return Err(Error::Invalid(format!("Close Minecraft and {} first. {} is in use", f.from, i.rel))),
            Err(e) => return Err(Error::io(format!("Could not copy {}", i.rel), e)),
        }
        ctx.add_bytes(i.size);
        ctx.add_item();
        Ok(())
    })?;

    let items = track(http, &game, &mut notes, ctx)?;
    let d = crate::settings::Settings::default();
    let jvm_args = if crate::settings::validate_jvm_args(&f.jvm_args).is_ok() { f.jvm_args.clone() } else { notes.push("Its Java arguments were left out, because NorthstarClient does not allow one of them".into()); String::new() };
    let p = Profile {
        schema: 1, id: Uuid::new_v4(), name: profile::unique_name(all, &profile::check_name(&f.name)?), snapshot: !f.game.chars().all(|c| c.is_ascii_digit() || c == '.'), game_version: f.game.clone(), loader, custom_dir: None, java: Default::default(),
        memory_mb: crate::settings::clamp_memory(f.memory_mb.unwrap_or(memory_mb), crate::sys::total_memory_mb()), jvm_args, window: f.window.map(|w| (w.0.clamp(640, 7680), w.1.clamp(480, 4320))).unwrap_or(d.window), fullscreen: f.fullscreen,
        created: now_unix(), last_played: None, play_seconds: 0, pending_options: BTreeMap::new(), renderer_trial: None, companion: false, menu: true, menu_plain: false, stars: false, keep_land: false, practice: true,
    };
    write_json(&new.join("content.json"), &content::Manifest { schema: 1, items })?;
    write_json(&new.join("profile.json"), &p)?;
    ctx.check()?;
    fs::rename(&new, p.dir(paths)).map_err(|e| Error::io("Could not finish the import", e))?;
    Ok((p, notes))
}

/// The list of mods and packs. Files that Modrinth knows can be updated from now on; only their checksums are sent.
fn track(http: &Http, game: &Path, notes: &mut Vec<String>, ctx: &JobCtx) -> Result<Vec<ContentItem>> {
    let mut found = vec![];
    for kind in ContentKind::IN_PROFILE {
        for e in fs::read_dir(game.join(kind.folder())).into_iter().flatten().flatten().filter(|e| e.path().is_file()) {
            let raw = e.file_name().to_string_lossy().into_owned();
            let name = raw.strip_suffix(".disabled").unwrap_or(&raw).to_owned();
            if name.to_ascii_lowercase().ends_with(kind.extension()) { found.push((kind, e.path(), name)); }
        }
    }
    ctx.stage("Checking files", 0, found.len() as u64);
    let read = Mutex::new(vec![]);
    let places: Vec<usize> = (0..found.len()).collect();
    parallel(ctx, &places, 4, |n| {
        let (kind, file, _) = &found[*n];
        let r = archive::inspect(file, kind.archive(), &Limits::pack());
        read.lock().unwrap_or_else(|e| e.into_inner()).push((*n, r, hash_file(file)?));
        ctx.add_item();
        Ok(())
    })?;
    let mut read = read.into_inner().unwrap_or_else(|e| e.into_inner());
    read.sort_by_key(|r| r.0);
    ctx.stage("Asking Modrinth about the files", 0, 0);
    let known = if read.is_empty() { HashMap::new() } else {
        match (Modrinth { http, cancel: &ctx.cancel }).known(&read.iter().map(|r| r.2.1.sha512.clone()).collect::<Vec<_>>()) {
            Ok(k) => k,
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(e) => { notes.push(format!("The mods are here, but NorthstarClient can't update them, because Modrinth could not be asked about them. {e}")); HashMap::new() }
        }
    };
    let (mut items, mut seen) = (vec![], HashSet::new());
    for (n, r, (size, h)) in read {
        let (kind, _, name) = &found[n];
        if !seen.insert((kind.folder(), name.to_lowercase())) { continue; }
        // It was in use before, so it stays; the list then shows it as a file nobody vouches for.
        let r = match r { Ok(r) => r, Err(e) => { notes.push(format!("{name} was copied, but could not be checked. {e}")); continue } };
        let v = known.get(&h.sha512);
        let url = v.and_then(|v| v.files.iter().find(|x| x.hashes.sha512.eq_ignore_ascii_case(&h.sha512))).map(|x| x.url.clone());
        let deps = |k: DepKind| v.into_iter().flat_map(|v| &v.dependencies).filter(|d| d.dependency_type == k).filter_map(|d| d.project_id.clone()).collect::<Vec<_>>();
        let source = match (v, url) { (Some(v), Some(file_url)) => Source::Modrinth { page: content::page_url(*kind, &v.project_id), project_id: v.project_id.clone(), version_id: v.id.clone(), file_url }, _ => Source::Local { original_name: name.clone() } };
        let (title, version, mod_id) = match r.mod_meta { Some(m) => (if m.name.is_empty() { name.clone() } else { m.name }, m.version, Some(m.id)), None => (name.clone(), v.map(|v| archive::clean(&v.version_number)).unwrap_or_default(), None) };
        items.push(ContentItem {
            id: Uuid::new_v4(), kind: *kind, file_name: name.clone(), enabled: true, present: true, title, version, source, license: String::new(), sha512: h.sha512, size, installed_at: now_unix(), mod_id, dependency: false,
            requires: deps(DepKind::Required), incompatible: deps(DepKind::Incompatible), formats: r.pack_meta.map(|m| (m.min_format, m.max_format)), game_versions: v.map(|v| v.game_versions.clone()).unwrap_or_default(), loaders: v.map(|v| v.loaders.clone()).unwrap_or_default(), fit: Default::default(), conflicts: vec![],
        });
    }
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn logs_caches_and_accounts_stay_behind() {
        for f in ["logs/latest.log", ".fabric/remappedJars/a.jar", "crash-reports/a.txt", "hs_err_pid1.log", "saves/a/session.lock", "essential/microsoft_accounts.json", "launcher_accounts.json", "downloads/x", "default/cookie.jar.db-wal", "phone/accounts/1.dat", ".ichor/genesis.log"] { assert_eq!(part(f, false), None, "{f}"); }
        assert_eq!([part("saves/a/level.dat", true), part("screenshots/a.png", true), part(".voxy/a/b", false), part("mods/a.jar", true), part("options.txt", true), part("wwaypoints/a.json", false)], [Some(Part::Worlds), Some(Part::Screenshots), Some(Part::Land), Some(Part::Main), Some(Part::Main), Some(Part::Main)]);
        for f in ["assets/objects/a", "libraries/a.jar", "launcher_log.txt", "clientId_v2.txt", "webcache2/a"] { assert_eq!(part(f, true), None, "{f}"); }
    }
    #[test]
    fn memory_comes_out_of_java_arguments() {
        assert_eq!(java_line("-Xmx4G -Xms1G -XX:+UseG1GC"), (Some(4096), "-XX:+UseG1GC".into()));
        assert_eq!((java_line("-Xmx3000m").0, java_line("-Xmxlots").0, java_line("")), (Some(3000), None, (None, String::new())));
    }
}
