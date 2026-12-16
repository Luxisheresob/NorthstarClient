//! Keeps cheat clients out of the game. Mod files are read, never run, and compared with what known cheat clients
//! look like. Programs that push code into a running game are handled in `launch`, which closes the game process to them.
//!
//! This is not an anti-cheat. A client that hides its names, or a program with administrator rights, can get past it,
//! and "nothing found" never means that a mod is safe.
use crate::error::{Error, Result};
use crate::content::{self, ContentKind};
use crate::loaders::LoaderKind;
use crate::net::hash_file;
use crate::paths::{Paths, now_unix, read_json, write_json};
use crate::profile::Profile;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io::{Cursor, Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::SystemTime;

/// Folders inside the JAR that belong to one cheat client and to nothing else.
const CODE: [(&str, &str); 16] = [
    ("dev/zprestige/", "Prestige Client"), ("meteordevelopment/meteorclient/", "Meteor Client"), ("minegame159/meteorclient/", "Meteor Client"), ("net/wurstclient/", "Wurst"),
    ("net/ccbluex/liquidbounce/", "LiquidBounce"), ("org/bleachhack/", "BleachHack"), ("bleach/hack/", "BleachHack"), ("net/aoba/", "Aoba"), ("thunder/hack/", "ThunderHack"),
    ("me/zeroeightsix/kami/", "KAMI"), ("com/lambda/client/", "Lambda"), ("me/earth/earthhack/", "3arthh4ck"), ("mathax/client/", "MatHax"), ("org/rusherhack/", "RusherHack"),
    ("dev/lvstrng/argon/", "Argon"), ("skid/krypton/", "Krypton Client"),
];
/// Mod IDs of cheat clients. Names that harmless mods use too, such as "prestige" and "krypton", are left out on purpose.
const IDS: [(&str, &str); 8] = [("meteor-client", "Meteor Client"), ("wurst", "Wurst"), ("liquidbounce", "LiquidBounce"), ("bleachhack", "BleachHack"), ("aoba", "Aoba"), ("thunderhack", "ThunderHack"), ("mathax", "MatHax"), ("rusherhack", "RusherHack")];
/// What cheat clients call their functions, without spaces. One of these proves nothing, so several are needed.
const WORDS: [(&str, &str); 24] = [
    ("autocrystal", "Auto Crystal"), ("crystalaura", "Crystal Aura"), ("killaura", "Kill Aura"), ("triggerbot", "Trigger Bot"), ("aimassist", "Aim Assist"), ("aimbot", "Aimbot"), ("silentaim", "Silent Aim"),
    ("autototem", "Auto Totem"), ("autoinventorytotem", "Auto Inventory Totem"), ("anchormacro", "Anchor Macro"), ("anchoraura", "Anchor Aura"), ("autoanchor", "Auto Anchor"), ("bedaura", "Bed Aura"),
    ("autodoublehand", "Auto Double Hand"), ("doubleanchor", "Double Anchor"), ("hitcrystal", "Hit Crystal"), ("autohitcrystal", "Auto Hit Crystal"), ("crystaloptimizer", "Crystal Optimizer"), ("shielddisabler", "Shield Disabler"),
    ("fakelag", "Fake Lag"), ("pingspoof", "Ping Spoof"), ("nofall", "No Fall"), ("antiknockback", "Anti Knockback"), ("selfdestruct", "Self Destruct"),
];
const ENOUGH: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level { /// It is this client. There is no way to allow it.
    Known, /// It has the functions of one. The player can look at it and allow it.
    Suspicious }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding { pub file: PathBuf, pub level: Level, /// Name of the client, or what the file says it is.
    pub name: String, pub why: String }
impl Finding {
    pub fn file_name(&self) -> String { self.file.file_name().unwrap_or_default().to_string_lossy().into_owned() }
}

type Seen = HashMap<(PathBuf, u64, Option<SystemTime>), Option<Finding>>;
static SEEN: LazyLock<Mutex<Seen>> = LazyLock::new(Default::default);

/// Look at one mod file. Files that can't be read as a JAR are left to the checks for damaged files.
pub fn scan(file: &Path) -> Option<Finding> {
    let m = fs::metadata(file).ok()?;
    let key = (file.to_path_buf(), m.len(), m.modified().ok());
    if let Some(r) = SEEN.lock().unwrap_or_else(|e| e.into_inner()).get(&key) { return r.clone(); }
    let r = fs::File::open(file).ok().and_then(|f| look(std::io::BufReader::new(f), file));
    let mut s = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if s.len() > 4000 { s.clear(); }
    s.insert(key, r.clone());
    r
}
/// The same for a file inside a pack that has not been unpacked yet.
pub fn scan_bytes(name: &str, b: &[u8]) -> Option<Finding> { look(Cursor::new(b), Path::new(name)) }

fn look(r: impl Read + Seek, file: &Path) -> Option<Finding> {
    let (mut words, mut budget, mut title) = (BTreeSet::new(), 1u64 << 30, None);
    if let Some((name, why)) = walk(r, 0, &mut words, &mut budget, &mut title) { return Some(Finding { file: file.into(), level: Level::Known, name, why }); }
    (words.len() >= ENOUGH).then(|| Finding { file: file.into(), level: Level::Suspicious, name: title.unwrap_or_else(|| "Unnamed mod".into()), why: format!("It has the functions of a cheat client: {}", words.into_iter().collect::<Vec<_>>().join(", ")) })
}
/// Returns the client's name and the reason as soon as one is recognised; otherwise collects suspicious words.
fn walk<R: Read + Seek>(r: R, depth: u8, words: &mut BTreeSet<&'static str>, budget: &mut u64, title: &mut Option<String>) -> Option<(String, String)> {
    let mut z = zip::ZipArchive::new(r).ok()?;
    for i in 0..z.len().min(120_000) {
        let Ok(e) = z.by_index(i) else { continue };
        let Ok(name) = e.name().map(|n| n.into_owned()) else { continue };
        if let Some((_, c)) = CODE.iter().find(|(p, _)| name.starts_with(p)) { return Some((c.to_string(), format!("It contains the code of {c}"))); }
        let lower = name.to_ascii_lowercase();
        let want = lower.ends_with(".class") || lower == "fabric.mod.json" || lower == "quilt.mod.json" || lower.ends_with(".jar") && depth < 3;
        if !want || e.size() > 128 << 20 || *budget == 0 { continue; }
        let mut b = vec![];
        if e.take((*budget).min(128 << 20)).read_to_end(&mut b).is_err() { continue; }
        *budget = budget.saturating_sub(b.len() as u64);
        if lower.ends_with(".class") {
            if let Some(w) = word(name.rsplit('/').next().unwrap_or("").trim_end_matches(".class")) { words.insert(w); }
            constants(&b, |t| if let Some(w) = word(t) { words.insert(w); });
        } else if lower.ends_with(".jar") {
            if let Some(k) = walk(Cursor::new(b), depth + 1, words, budget, title) { return Some(k); }
        } else if let Ok(v) = serde_json::from_slice::<Value>(&b) {
            let q = &v["quilt_loader"];
            let id = v["id"].as_str().or(q["id"].as_str()).unwrap_or("");
            if let Some((_, c)) = IDS.iter().find(|x| x.0 == id) { return Some((c.to_string(), format!("It says itself that it is {c}"))); }
            let needs = |id: &str| v["depends"].get(id).is_some() || q["depends"].as_array().is_some_and(|a| a.iter().any(|d| d.as_str().or(d["id"].as_str()) == Some(id)));
            if let Some((_, c)) = IDS.iter().find(|x| needs(x.0)) { return Some((c.to_string(), format!("It is an add-on for {c}"))); }
            if depth == 0 && title.is_none() { *title = v["name"].as_str().or(q["metadata"]["name"].as_str()).map(crate::archive::clean).filter(|s| !s.is_empty()); }
        }
    }
    None
}
/// Compare a name without regard to case, spaces, hyphens and full-width letters, which are used to hide it.
fn word(t: &str) -> Option<&'static str> {
    if t.len() > 80 { return None; }
    let mut s = String::with_capacity(t.len());
    for c in t.chars() {
        let c = match c as u32 { n @ 0xFF01..=0xFF5E => char::from_u32(n - 0xFEE0).unwrap_or(c), _ => c };
        if c.is_ascii_alphanumeric() { s.push(c.to_ascii_lowercase()); } else if !matches!(c, ' ' | '-' | '_') && !matches!(c as u32, 0x200B..=0x200D | 0xFEFF) { return None; }
    }
    WORDS.iter().find(|w| w.0 == s).map(|w| w.1)
}
/// The texts in a class file's constant pool. Stops quietly at anything unexpected.
fn constants(b: &[u8], mut f: impl FnMut(&str)) {
    if b.len() < 10 || b[..4] != [0xCA, 0xFE, 0xBA, 0xBE] { return; }
    let n = u16::from_be_bytes([b[8], b[9]]) as u32;
    let (mut at, mut i) = (10usize, 1u32);
    while i < n {
        let Some(tag) = b.get(at) else { return };
        at += 1;
        at += match tag {
            1 => {
                let Some(l) = b.get(at..at + 2) else { return };
                let l = u16::from_be_bytes([l[0], l[1]]) as usize;
                let Some(t) = b.get(at + 2..at + 2 + l) else { return };
                if let Ok(t) = std::str::from_utf8(t) { f(t); }
                2 + l
            }
            3 | 4 | 9..=12 | 17 | 18 => 4,
            5 | 6 => { i += 1; 8 }
            7 | 8 | 16 | 19 | 20 => 2,
            15 => 3,
            _ => return,
        };
        i += 1;
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Allowed { pub sha512: String, pub file: String, pub at: i64 }
fn list_file(paths: &Paths) -> PathBuf { paths.root.join("allowed-mods.json") }
pub fn allowed(paths: &Paths) -> Vec<Allowed> { read_json(&list_file(paths)).unwrap_or_default() }
/// The player has looked at a suspicious file and wants to use it. This counts for exactly this file, and never for a known client.
pub fn allow(paths: &Paths, f: &Finding) -> Result<()> {
    if scan(&f.file).is_none_or(|x| x.level == Level::Known) { return Err(Error::Blocked(format!("{} can't be allowed", f.file_name()))); }
    let (h, mut v) = (hash_file(&f.file)?.1.sha512, allowed(paths));
    v.retain(|a| a.sha512 != h);
    v.push(Allowed { sha512: h, file: f.file_name(), at: now_unix() });
    write_json(&list_file(paths), &v)
}
pub fn forget(paths: &Paths, sha512: &str) -> Result<()> { let mut v = allowed(paths); v.retain(|a| a.sha512 != sha512); write_json(&list_file(paths), &v) }

/// Everything that the game would load from this profile's mods folder and that should not run.
pub fn check(paths: &Paths, p: &Profile) -> Vec<Finding> {
    fn jars(d: &Path, depth: u8, out: &mut Vec<PathBuf>) {
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            let f = e.path();
            // Quilt also looks into subfolders.
            if f.is_dir() { if depth < 4 { jars(&f, depth + 1, out); } } else if f.extension().is_some_and(|x| x.eq_ignore_ascii_case("jar")) { out.push(f); }
        }
    }
    // Without a loader, the game does not look at mods at all.
    if p.loader.kind == LoaderKind::Vanilla { return vec![]; }
    let mut files = vec![];
    jars(&p.game_dir(paths).join("mods"), 0, &mut files);
    let (next, found) = (AtomicUsize::new(0), Mutex::new(vec![]));
    std::thread::scope(|s| for _ in 0..files.len().min(4) {
        s.spawn(|| while let Some(f) = files.get(next.fetch_add(1, Ordering::Relaxed)) { if let Some(x) = scan(f) { found.lock().unwrap_or_else(|e| e.into_inner()).push(x); } });
    });
    let mut v = found.into_inner().unwrap_or_else(|e| e.into_inner());
    if v.iter().any(|f| f.level == Level::Suspicious) {
        let ok = allowed(paths);
        v.retain(|f| f.level == Level::Known || !hash_file(&f.file).is_ok_and(|h| ok.iter().any(|a| a.sha512 == h.1.sha512)));
    }
    v.sort_by(|a, b| a.file.cmp(&b.file));
    v
}
/// Switch files off by giving them a name that loaders skip.
pub fn switch_off(paths: &Paths, p: &mut Profile, files: &[PathBuf]) -> Result<()> {
    let items = content::list(paths, p)?;
    for f in files {
        match items.iter().find(|i| i.kind == ContentKind::Mod && i.enabled && &content::path_of(paths, p, i) == f) {
            Some(i) => content::set_enabled(paths, p, i.id, false)?,
            None => { let mut to = f.clone().into_os_string(); to.push(".disabled"); if f.is_file() { fs::rename(f, &to).map_err(|e| Error::io("Could not switch the file off", e))?; } }
        }
    }
    Ok(())
}
/// Refuse a file that is a known cheat client.
pub fn refuse(file: &Path) -> Result<()> {
    match scan(file).filter(|f| f.level == Level::Known) { Some(f) => Err(Error::Blocked(format!("{} is a cheat client ({}), and NorthstarClient does not install those", f.file_name(), f.name))), None => Ok(()) }
}
