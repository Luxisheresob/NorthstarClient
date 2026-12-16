//! Reading untrusted ZIP and JAR files. Nothing inside an archive is ever executed.
use crate::error::{Error, Result};
use crate::paths::{join_inside, safe_relative};
use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::path::Path;

pub struct Limits { pub entries: usize, pub total: u64, pub file: u64, pub ratio: u64 }
impl Limits {
    pub fn pack() -> Self { Limits { entries: 120_000, total: 4 << 30, file: 1 << 30, ratio: 300 } }
    pub fn small() -> Self { Limits { entries: 1000, total: 10 << 20, file: 5 << 20, ratio: 100 } }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { Mod, ResourcePack, Shader, Modpack }

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModMeta { pub id: String, pub name: String, pub version: String, pub loader: &'static str, pub minecraft: Option<String>,
    /// Mod ID and version range of everything the author says it can't run with.
    pub breaks: Vec<(String, String)>,
    /// IDs of mods it can't run without.
    pub depends: Vec<String>,
    /// The mod replaces the game's world renderer, by its own statement. Only one such mod can be active.
    pub renderer: bool }
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PackMeta { pub description: String, pub min_format: u32, pub max_format: u32 }

#[derive(Clone, Debug, Default)]
pub struct Report { pub files: usize, pub unpacked: u64, pub mod_meta: Option<ModMeta>, pub pack_meta: Option<PackMeta>, pub native_code: bool, pub other_loader: Option<&'static str> }

const LAUNCHERS: [&str; 16] = ["exe", "bat", "cmd", "com", "ps1", "psm1", "vbs", "vbe", "wsf", "hta", "msi", "msix", "scr", "lnk", "pif", "reg"];
const NATIVE: [&str; 4] = ["dll", "so", "dylib", "jnilib"];

fn open(path: &Path) -> Result<zip::ZipArchive<fs::File>> {
    Ok(zip::ZipArchive::new(fs::File::open(path).map_err(|e| Error::io(format!("Could not open {}", path.file_name().unwrap_or_default().to_string_lossy()), e))?)?)
}

/// File types that Windows would run when opened.
pub fn is_program(name: &str) -> bool { name.rsplit_once('.').is_some_and(|(_, e)| LAUNCHERS.contains(&e.to_ascii_lowercase().as_str())) }

/// Check every entry before anything is written: names, sizes, duplicates, links and program files.
pub fn inspect(path: &Path, kind: Kind, limits: &Limits) -> Result<Report> {
    let mut z = open(path)?;
    let mut r = Report::default();
    if z.is_empty() { return Err(Error::invalid("The archive is empty")); }
    if z.len() > limits.entries { return Err(Error::Blocked("the archive contains an unreasonable number of files".into())); }
    let mut seen = HashSet::new();
    for i in 0..z.len() {
        let e = z.by_index_raw(i)?;
        let name = e.name()?.into_owned();
        let rel = safe_relative(&name)?;
        if e.encrypted() { return Err(Error::Blocked("the archive is password protected".into())); }
        if e.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) { return Err(Error::Blocked(format!("“{}” is a link to another file", name.escape_debug()))); }
        if e.is_dir() { continue; }
        // Windows treats names that differ only in case as the same file.
        if !seen.insert(rel.to_string_lossy().to_lowercase()) { return Err(Error::Blocked(format!("“{}” appears twice in the archive", name.escape_debug()))); }
        r.files += 1;
        r.unpacked = r.unpacked.saturating_add(e.size());
        if e.size() > limits.file || r.unpacked > limits.total || (e.size() > 10 << 20 && e.size() / e.compressed_size().max(1) > limits.ratio) {
            return Err(Error::Blocked("the archive would unpack to an unreasonable size".into()));
        }
        let ext = rel.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
        if LAUNCHERS.contains(&ext.as_str()) { return Err(Error::Blocked(format!("the archive contains a program file ({})", name.escape_debug()))); }
        if NATIVE.contains(&ext.as_str()) { r.native_code = true; }
        if matches!(kind, Kind::ResourcePack | Kind::Shader) && (r.native_code || matches!(ext.as_str(), "jar" | "class" | "js" | "sh")) { return Err(Error::Blocked(format!("a {} should not contain code ({})", if kind == Kind::Shader { "shader pack" } else { "resource pack" }, name.escape_debug()))); }
    }
    let names: HashSet<String> = z.file_names().map(|n| n.map(|n| n.into_owned())).collect::<std::result::Result<_, _>>()?;
    match kind {
        Kind::Mod => {
            for (file, loader) in [("quilt.mod.json", "Quilt"), ("fabric.mod.json", "Fabric")] {
                if r.mod_meta.is_none() && names.contains(file) { r.mod_meta = Some(mod_meta(&read_json(&mut z, file)?, loader)); }
            }
            if r.mod_meta.is_none() {
                r.other_loader = if names.contains("META-INF/neoforge.mods.toml") { Some("NeoForge") } else if names.contains("META-INF/mods.toml") || names.contains("mcmod.info") { Some("Forge") } else { None };
            }
        }
        Kind::ResourcePack => {
            if !names.contains("pack.mcmeta") {
                let nested = names.iter().any(|n| n.ends_with("/pack.mcmeta"));
                return Err(Error::invalid(if nested { "The pack is wrapped in an extra folder. Zip the contents of that folder instead." } else { "This ZIP is not a resource pack: it has no pack.mcmeta file." }));
            }
            r.pack_meta = Some(pack_meta(&read_json(&mut z, "pack.mcmeta")?)?);
            if !names.iter().any(|n| n.starts_with("assets/")) && !names.iter().any(|n| n.contains("/assets/")) { return Err(Error::invalid("This ZIP has no assets folder, so it would not change anything in the game")); }
        }
        Kind::Shader => if !names.iter().any(|n| n.starts_with("shaders/") || n.contains("/shaders/")) { return Err(Error::invalid("This ZIP is not a shader pack: it has no shaders folder")); },
        Kind::Modpack => if !names.contains("modrinth.index.json") { return Err(Error::invalid("This is not a Modrinth pack (.mrpack): it has no modrinth.index.json file")); },
    }
    Ok(r)
}

pub fn read_text(path: &Path, name: &str, max: u64) -> Result<String> { read_entry(&mut open(path)?, name, max) }
fn read_entry(z: &mut zip::ZipArchive<fs::File>, name: &str, max: u64) -> Result<String> {
    let mut b = vec![];
    z.by_name(name)?.take(max + 1).read_to_end(&mut b).map_err(|e| Error::Invalid(format!("{name} could not be unpacked ({e})")))?;
    if b.len() as u64 > max { return Err(Error::Blocked(format!("{name} is unreasonably large"))); }
    Ok(String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_owned())
}
fn read_json(z: &mut zip::ZipArchive<fs::File>, name: &str) -> Result<Value> {
    let t = read_entry(z, name, 1 << 20)?;
    // Some published mods have raw line breaks inside strings, which the game tolerates.
    serde_json::from_str(&t).or_else(|_| serde_json::from_str(&t.replace(['\n', '\r', '\t'], " "))).map_err(|e| Error::Invalid(format!("{name} is malformed ({e})")))
}
fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().map(text).collect(),
        Value::Object(o) => o.get("text").or(o.get("fallback")).map(text).unwrap_or_default() + &o.get("extra").map(text).unwrap_or_default(),
        _ => String::new(),
    }
}
/// Remove colour codes and control characters from names and descriptions.
pub fn clean(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() { if c == '§' { it.next(); } else if c.is_whitespace() { out.push(' ') } else if !c.is_control() { out.push(c) } }
    out.trim().chars().take(300).collect()
}
fn mod_meta(v: &Value, loader: &'static str) -> ModMeta {
    let (id, ver, name, deps) = if loader == "Quilt" { let q = &v["quilt_loader"]; (&q["id"], &q["version"], &q["metadata"]["name"], &q["depends"]) } else { (&v["id"], &v["version"], &v["name"], &v["depends"]) };
    let mc = match deps {
        Value::Object(o) => o.get("minecraft").cloned(),
        Value::Array(a) => a.iter().find(|d| d["id"] == "minecraft").map(|d| d["versions"].clone()),
        _ => None,
    };
    let mc = mc.map(|m| match m { Value::Array(a) => a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" or "), Value::String(s) => s, _ => String::new() }).filter(|s| !s.is_empty());
    let id = clean(id.as_str().unwrap_or(""));
    let range = |v: &Value| match v { Value::String(s) => s.clone(), Value::Array(a) => a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" || "), _ => "*".into() };
    let breaks = match if loader == "Quilt" { &v["quilt_loader"]["breaks"] } else { &v["breaks"] } {
        Value::Object(o) => o.iter().map(|(k, v)| (clean(k), range(v))).collect(),
        Value::Array(a) => a.iter().filter_map(|d| Some((clean(d.as_str().or(d["id"].as_str())?), range(&d["versions"])))).collect(),
        _ => vec![],
    };
    let depends = match deps { Value::Object(o) => o.keys().map(|k| clean(k)).collect(), Value::Array(a) => a.iter().filter_map(|d| Some(clean(d.as_str().or(d["id"].as_str())?))).collect(), _ => vec![] };
    let custom = if loader == "Quilt" { v } else { &v["custom"] };
    let renderer = custom["fabric-renderer-api-v1:contains_renderer"] == true;
    ModMeta { name: name.as_str().map(clean).filter(|s| !s.is_empty()).unwrap_or_else(|| id.clone()), id, version: clean(ver.as_str().unwrap_or("")), loader, minecraft: mc, breaks, depends, renderer }
}
pub fn pack_meta(v: &Value) -> Result<PackMeta> {
    let p = &v["pack"];
    let one = |v: &Value| v.as_u64().or(v[0].as_u64()).map(|n| n as u32);
    let base = one(&p["pack_format"]);
    let s = &p["supported_formats"];
    let (lo, hi) = match s { Value::Array(a) if a.len() == 2 => (one(&a[0]), one(&a[1])), Value::Object(_) => (one(&s["min_inclusive"]), one(&s["max_inclusive"])), Value::Number(_) => (one(s), one(s)), _ => (None, None) };
    let lo = one(&p["min_format"]).or(lo).or(base).ok_or_else(|| Error::invalid("The pack does not say which Minecraft version it is for"))?;
    Ok(PackMeta { description: clean(&text(&p["description"])), min_format: lo, max_format: one(&p["max_format"]).or(hi).or(base).unwrap_or(lo).max(lo) })
}

/// Unpack accepted entries below `dest`. Call `inspect` first for player-supplied files; the checks that
/// matter for safety are repeated here so this function is safe by itself.
pub fn extract(path: &Path, dest: &Path, limits: &Limits, mut accept: impl FnMut(&str) -> bool) -> Result<usize> {
    let mut z = open(path)?;
    if z.len() > limits.entries { return Err(Error::Blocked("the archive contains an unreasonable number of files".into())); }
    let (mut total, mut count) = (0u64, 0);
    for i in 0..z.len() {
        let mut e = z.by_index(i)?;
        let name = e.name()?.into_owned();
        if e.is_dir() || !accept(&name) { safe_relative(&name)?; continue; }
        if e.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) { return Err(Error::Blocked("the archive contains a link to another file".into())); }
        let out = join_inside(dest, &name)?;
        fs::create_dir_all(out.parent().unwrap()).map_err(|e| Error::io("Could not create a folder", e))?;
        let mut f = fs::File::create(&out).map_err(|e| Error::io("Could not write an unpacked file", e))?;
        let mut buf = [0u8; 32 * 1024];
        let mut size = 0u64;
        loop {
            // Count real bytes: the size stated in the archive may be a lie.
            let n = e.read(&mut buf).map_err(|e| Error::Invalid(format!("“{}” is damaged ({e})", name.escape_debug())))?;
            if n == 0 { break; }
            size += n as u64;
            total += n as u64;
            if size > limits.file || total > limits.total { return Err(Error::Blocked("the archive unpacks to an unreasonable size".into())); }
            f.write_all(&buf[..n]).map_err(|e| Error::io("Could not write an unpacked file", e))?;
        }
        count += 1;
    }
    Ok(count)
}
