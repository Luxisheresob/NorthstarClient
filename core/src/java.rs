//! Finding a suitable Java, or installing Mojang's own runtime into NorthstarClient's folder.
//! Nothing here changes JAVA_HOME, PATH or any other system-wide Java setting.
use crate::error::{Error, Result};
use crate::jobs::{JobCtx, parallel};
use crate::mojang::JavaReq;
use crate::net::{Expect, Http, Service, already_valid};
use crate::paths::{Paths, check_file_name, join_inside, safe_relative};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const RUNTIMES: &str = "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JavaInstall { pub home: PathBuf, pub major: u32, pub version: String, pub x64: bool, pub managed: bool }
impl JavaInstall {
    /// `javaw.exe` runs without opening a console window.
    pub fn exe(&self) -> PathBuf { let w = self.home.join("bin").join("javaw.exe"); if w.is_file() { w } else { self.home.join("bin").join("java.exe") } }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum JavaChoice { #[default] Auto, Custom(PathBuf) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit { Exact, Newer, Wrong }
/// Minecraft states the Java version it was built for. Mod loaders from that time often crash on newer Java
/// (Quilt on 1.21.1 does with Java 25), so a newer one is never chosen automatically, only by the player.
pub fn fit(required: u32, have: u32) -> Fit {
    if have == required { Fit::Exact } else if required >= 17 && have > required { Fit::Newer } else { Fit::Wrong }
}

/// `1.8.0_51` is Java 8, `25.0.4` is Java 25.
pub fn parse_major(v: &str) -> Option<u32> {
    let mut p = v.trim().trim_matches('"').split(['.', '_', '-', '+']);
    match p.next()?.parse().ok()? { 1 => p.next()?.parse().ok(), n => Some(n) }
}

/// Read the `release` file every modern JDK and JRE ships; no program has to be started.
pub fn inspect(home: &Path) -> Option<JavaInstall> {
    if !home.join("bin").join("java.exe").is_file() { return None; }
    let text = fs::read_to_string(home.join("release")).ok().or_else(|| fs::read_to_string(home.parent()?.join("release")).ok())?;
    let get = |k: &str| text.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=')).map(|v| v.trim().trim_matches('"').to_string());
    let version = get("JAVA_VERSION")?;
    let arch = get("OS_ARCH").unwrap_or_else(|| "x86_64".into());
    Some(JavaInstall { home: home.to_path_buf(), major: parse_major(&version)?, version, x64: matches!(arch.as_str(), "amd64" | "x86_64" | "x64"), managed: false })
}

/// Accept a Java folder, its `bin` folder, or the executable itself.
pub fn inspect_selected(path: &Path) -> Result<JavaInstall> {
    let mut p = path;
    for _ in 0..3 {
        if let Some(j) = inspect(p) { return Ok(j); }
        match p.parent() { Some(x) => p = x, None => break }
    }
    Err(Error::invalid("That is not a Java folder NorthstarClient recognises. Pick the folder that contains “bin” and “release”."))
}

pub fn detect(paths: &Paths) -> Vec<JavaInstall> {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let mut homes: Vec<(PathBuf, bool)> = vec![];
    let children = |p: PathBuf| fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect::<Vec<_>>();
    homes.extend(children(paths.runtimes()).into_iter().map(|p| (p, true)));
    homes.extend(env("JAVA_HOME").map(|p| (p, false)));
    for pf in [env("ProgramFiles"), env("ProgramFiles(x86)"), env("LOCALAPPDATA").map(|p| p.join("Programs"))].into_iter().flatten() {
        for vendor in ["Java", "Eclipse Adoptium", "Microsoft", "Zulu", "BellSoft", "Amazon Corretto", "Semeru"] {
            homes.extend(children(pf.join(vendor)).into_iter().map(|p| (p, false)));
        }
    }
    // Runtimes the official launcher already downloaded (read-only use).
    let mut official: Vec<PathBuf> = env("ProgramFiles(x86)").map(|p| p.join("Minecraft Launcher").join("runtime")).into_iter().collect();
    official.extend(env("LOCALAPPDATA").map(|p| p.join(r"Packages\Microsoft.4297127D64EC6_8wekyb3d8bbwe\LocalCache\Local\runtime")));
    for o in official {
        for c in children(o) { let n = c.file_name().unwrap_or_default().to_owned(); homes.push((c.join("windows-x64").join(n), false)); }
    }
    let mut out: Vec<JavaInstall> = vec![];
    for (h, managed) in homes {
        if managed && !h.join(".complete").is_file() { continue; }
        if let Some(mut j) = inspect(&h) {
            j.managed = managed;
            let real = h.canonicalize().ok();
            if !out.iter().any(|o| o.home.canonicalize().ok() == real) { out.push(j); }
        }
    }
    out.sort_by_key(|j| std::cmp::Reverse(j.major));
    out
}

#[derive(Clone, Debug)]
pub enum Pick { Ready(JavaInstall, Option<String>), Missing(String) }

/// Choose a Java for a version, or explain exactly what is missing.
pub fn pick(choice: &JavaChoice, req: &JavaReq, found: &[JavaInstall]) -> Pick {
    let need = req.major_version;
    if let JavaChoice::Custom(p) = choice {
        return match inspect_selected(p) {
            Ok(j) if !j.x64 => Pick::Missing(format!("The selected Java {} is 32-bit. Minecraft {need}-era builds need 64-bit Java {need}.", j.version)),
            Ok(j) => match fit(need, j.major) {
                Fit::Exact => Pick::Ready(j, None),
                Fit::Newer => { let m = format!("Selected Java {} is newer than the Java {need} this version was made for. It usually works.", j.major); Pick::Ready(j, Some(m)) }
                Fit::Wrong => Pick::Missing(format!("The selected Java {} can't run this version. It needs Java {need}.", j.major)),
            },
            Err(e) => Pick::Missing(e.to_string()),
        };
    }
    let good: Vec<_> = found.iter().filter(|j| j.x64).collect();
    if let Some(j) = good.iter().find(|j| j.managed && fit(need, j.major) == Fit::Exact).or(good.iter().find(|j| fit(need, j.major) == Fit::Exact)) { return Pick::Ready((*j).clone(), None); }
    let have = if good.is_empty() { "no 64-bit Java was found".into() } else { format!("only Java {} was found", good.iter().map(|j| j.major.to_string()).collect::<Vec<_>>().join(", ")) };
    Pick::Missing(format!("This version needs Java {need}, but {have} on this computer."))
}

#[derive(Deserialize)]
struct Download { sha1: String, size: u64, url: String }
#[derive(Deserialize)]
struct Runtime { manifest: Download, version: RuntimeVersion }
#[derive(Deserialize)]
struct RuntimeVersion { name: String }
#[derive(Deserialize)]
struct RtManifest { files: BTreeMap<String, RtFile> }
#[derive(Deserialize)]
struct RtFile { #[serde(rename = "type")] kind: String, downloads: Option<RtDownloads> }
#[derive(Deserialize)]
struct RtDownloads { raw: Download }

/// Download Mojang's runtime for `component` into NorthstarClient's own `runtimes` folder.
pub fn install_runtime(http: &Http, paths: &Paths, component: &str, threads: usize, ctx: &JobCtx) -> Result<JavaInstall> {
    check_file_name(component)?;
    ctx.stage("Looking up the Java runtime", 0, 0);
    let mut all: BTreeMap<String, BTreeMap<String, Vec<Runtime>>> = http.get_json(Service::Mojang, RUNTIMES, &ctx.cancel)?;
    let platform = if cfg!(target_arch = "aarch64") { "windows-arm64" } else { "windows-x64" };
    let rt = all.get_mut(platform).and_then(|m| m.remove(component)).and_then(|v| v.into_iter().next())
        .ok_or_else(|| Error::Setup(format!("Mojang offers no “{component}” runtime for this computer. Select an installed Java instead.")))?;
    let staging = paths.new_staging()?;
    let mf = staging.dir.join("manifest.json");
    http.download(Service::Mojang, &rt.manifest.url, &mf, &staging.dir, &Expect::sha1(&rt.manifest.sha1, Some(rt.manifest.size)), &JobCtx::default())?;
    let man: RtManifest = crate::paths::read_json(&mf)?;
    let files: Vec<(PathBuf, Download)> = man.files.into_iter().filter(|(_, f)| f.kind == "file").filter_map(|(p, f)| Some((p, f.downloads?.raw)))
        .map(|(p, d)| Ok((safe_relative(&p)?, d))).collect::<Result<_>>()?;
    let total: u64 = files.iter().map(|f| f.1.size).sum();
    crate::install::need_space(&paths.root, total)?;
    ctx.stage(format!("Downloading Java {}", rt.version.name), total, files.len() as u64);
    let new = staging.dir.join("java");
    parallel(ctx, &files, threads, |(rel, d)| {
        let dest = join_inside(&new, &rel.to_string_lossy())?;
        let e = Expect::sha1(&d.sha1, Some(d.size));
        if already_valid(&dest, &e, true) { return Ok(()); }
        http.download(Service::Mojang, &d.url, &dest, &staging.dir, &e, ctx).map(drop)
    })?;
    let mut j = inspect(&new).ok_or_else(|| Error::Integrity("the downloaded Java runtime is incomplete".into()))?;
    fs::write(new.join(".complete"), &rt.version.name).map_err(|e| Error::io("Could not finish the Java install", e))?;
    let dest = paths.runtimes().join(component);
    if dest.exists() { fs::remove_dir_all(&dest).map_err(|e| Error::io("The old Java runtime is in use. Close Minecraft first", e))?; }
    fs::rename(&new, &dest).map_err(|e| Error::io("Could not move the Java runtime into place", e))?;
    j.home = dest;
    j.managed = true;
    Ok(j)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn j(major: u32, managed: bool) -> JavaInstall { JavaInstall { home: format!("C:\\j{major}").into(), major, version: major.to_string(), x64: true, managed } }
    fn req(n: u32) -> JavaReq { JavaReq { component: "x".into(), major_version: n } }
    #[test]
    fn versions_and_fit() {
        assert_eq!(parse_major("1.8.0_51"), Some(8));
        assert_eq!(parse_major("25.0.4"), Some(25));
        assert_eq!(fit(8, 25), Fit::Wrong);
        assert_eq!(fit(21, 25), Fit::Newer);
        assert_eq!(fit(25, 21), Fit::Wrong);
    }
    #[test]
    fn picks_exact_or_explains() {
        let found = [j(25, false), j(22, false), j(17, true)];
        assert!(matches!(pick(&JavaChoice::Auto, &req(17), &found), Pick::Ready(x, None) if x.major == 17));
        assert!(matches!(pick(&JavaChoice::Auto, &req(21), &found), Pick::Missing(m) if m.contains("needs Java 21") && m.contains("25, 22, 17")));
        assert!(matches!(pick(&JavaChoice::Auto, &req(8), &found), Pick::Missing(m) if m.contains("Java 8")));
    }
}
