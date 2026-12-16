//! Mojang's official version metadata: typed models, validation, and platform rules.
use crate::error::{Error, Result};
use crate::net::{Expect, Service, check_url};
use crate::paths::{check_file_name, safe_relative};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

pub const MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
pub const RESOURCES: &str = "https://resources.download.minecraft.net";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum VersionKind {
    #[default]
    Release,
    Snapshot,
    OldBeta,
    OldAlpha,
    #[serde(other)]
    Other,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VersionRef {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: VersionKind,
    pub url: String,
    pub sha1: String,
    #[serde(rename = "releaseTime")]
    pub release_time: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Latest { pub release: String, pub snapshot: String }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Manifest { pub latest: Latest, pub versions: Vec<VersionRef> }

fn is_sha1(s: &str) -> bool { s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()) }

impl Manifest {
    /// Parse and keep only entries that are safe to use. Fails if nothing usable is left.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let mut m: Manifest = serde_json::from_slice(bytes)?;
        m.versions.retain(|v| check_file_name(&v.id).is_ok() && is_sha1(&v.sha1) && check_url(Service::Mojang, &v.url).is_ok());
        if !m.versions.iter().any(|v| v.kind == VersionKind::Release) {
            return Err(Error::invalid("Mojang's version list contained no usable releases"));
        }
        Ok(m)
    }
    pub fn find(&self, id: &str) -> Option<&VersionRef> { self.versions.iter().find(|v| v.id == id) }
    /// Newest first. Snapshots only when asked for; alpha and beta builds are never offered.
    pub fn listed(&self, snapshots: bool) -> impl Iterator<Item = &VersionRef> {
        self.versions.iter().filter(move |v| v.kind == VersionKind::Release || snapshots && v.kind == VersionKind::Snapshot)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum OneOrMany { One(String), Many(Vec<String>) }
impl OneOrMany {
    pub fn iter(&self) -> std::slice::Iter<'_, String> {
        match self { OneOrMany::One(s) => std::slice::from_ref(s).iter(), OneOrMany::Many(v) => v.iter() }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Arg {
    Plain(String),
    Ruled { #[serde(default)] rules: Vec<Rule>, value: OneOrMany },
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct OsRule {
    #[serde(skip_serializing_if = "Option::is_none")] pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")] pub arch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")] pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")] pub version_range: Option<VersionRange>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct VersionRange { pub min: Option<String>, pub max: Option<String> }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rule {
    pub action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub os: Option<OsRule>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub features: Option<BTreeMap<String, bool>>,
}

/// The computer and launch features that rules are evaluated against.
#[derive(Clone, Debug)]
pub struct Env { pub os_version: String, pub arch: &'static str, pub features: Vec<&'static str> }
impl Env {
    pub fn current() -> Self {
        let arch = if cfg!(target_arch = "aarch64") { "arm64" } else if cfg!(target_arch = "x86") { "x86" } else { "x86_64" };
        Env { os_version: crate::sys::os_version(), arch, features: vec![] }
    }
}
fn num(v: &str) -> Vec<u64> { v.split('.').map(|p| p.parse().unwrap_or(0)).collect() }

impl Rule {
    fn applies(&self, env: &Env) -> bool {
        if let Some(os) = &self.os {
            if os.name.as_deref().is_some_and(|n| n != "windows") { return false; }
            if os.arch.as_deref().is_some_and(|a| a != env.arch) { return false; }
            if let Some(re) = &os.version {
                // A pattern we cannot evaluate must not enable anything.
                if !regex_lite::Regex::new(re).is_ok_and(|r| r.is_match(&env.os_version)) { return false; }
            }
            if let Some(r) = &os.version_range {
                let v = num(&env.os_version);
                if r.min.as_deref().is_some_and(|m| v < num(m)) || r.max.as_deref().is_some_and(|m| v >= num(m)) { return false; }
            }
        }
        self.features.as_ref().is_none_or(|f| f.iter().all(|(k, want)| env.features.contains(&k.as_str()) == *want))
    }
}
/// Mojang semantics: no rules means allowed; otherwise the last matching rule decides, default deny.
pub fn allowed(rules: &[Rule], env: &Env) -> bool {
    rules.is_empty() || rules.iter().rfind(|r| r.applies(env)).is_some_and(|r| r.action == "allow")
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Arguments {
    pub game: Vec<Arg>,
    pub jvm: Vec<Arg>,
    #[serde(rename = "default-user-jvm")] pub default_user_jvm: Vec<Arg>,
}
pub fn expand(args: &[Arg], env: &Env) -> Vec<String> {
    let mut out = vec![];
    for a in args {
        match a {
            Arg::Plain(s) => out.push(s.clone()),
            Arg::Ruled { rules, value } if allowed(rules, env) => out.extend(value.iter().cloned()),
            _ => {}
        }
    }
    out
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Artifact { #[serde(default)] pub path: Option<String>, pub sha1: String, pub size: u64, pub url: String }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LibDownloads { pub artifact: Option<Artifact>, pub classifiers: BTreeMap<String, Artifact> }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Extract { pub exclude: Vec<String> }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Library {
    pub name: String,
    #[serde(default)] pub downloads: Option<LibDownloads>,
    /// Maven repository, used by loader profiles.
    #[serde(default)] pub url: Option<String>,
    #[serde(default)] pub sha1: Option<String>,
    #[serde(default)] pub sha256: Option<String>,
    #[serde(default)] pub sha512: Option<String>,
    #[serde(default)] pub size: Option<u64>,
    #[serde(default)] pub rules: Vec<Rule>,
    #[serde(default)] pub natives: BTreeMap<String, String>,
    #[serde(default)] pub extract: Extract,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetIndexRef { pub id: String, pub sha1: String, pub size: u64, pub url: String, #[serde(default)] pub total_size: u64 }
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaReq { pub component: String, pub major_version: u32 }
impl Default for JavaReq { fn default() -> Self { JavaReq { component: "jre-legacy".into(), major_version: 8 } } }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LogFile { pub id: String, pub sha1: String, pub size: u64, pub url: String }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LogClient { pub argument: String, pub file: LogFile }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Logging { pub client: Option<LogClient> }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionJson {
    pub id: String,
    #[serde(default)] pub inherits_from: Option<String>,
    #[serde(default, rename = "type")] pub kind: VersionKind,
    pub main_class: String,
    #[serde(default)] pub arguments: Option<Arguments>,
    #[serde(default)] pub minecraft_arguments: Option<String>,
    #[serde(default)] pub libraries: Vec<Library>,
    #[serde(default)] pub asset_index: Option<AssetIndexRef>,
    #[serde(default)] pub downloads: BTreeMap<String, Artifact>,
    #[serde(default)] pub java_version: Option<JavaReq>,
    #[serde(default)] pub logging: Option<Logging>,
}

/// One file that must be present before launch.
#[derive(Clone, Debug)]
pub struct LibFile {
    pub key: String,
    pub rel: PathBuf,
    pub url: String,
    pub expect: Expect,
    /// Older versions: unpack the DLLs from this jar instead of putting it on the class path.
    pub unpack: Option<Vec<String>>,
}

/// `group:artifact:version[:classifier][@ext]` to (version-independent key, repository path).
pub fn maven_path(name: &str) -> Result<(String, String)> {
    let (coords, ext) = name.split_once('@').unwrap_or((name, "jar"));
    let p: Vec<&str> = coords.split(':').collect();
    let (3 | 4) = p.len() else { return Err(Error::Invalid(format!("Unknown library name “{name}”"))) };
    let cls = p.get(3).map(|c| format!("-{c}")).unwrap_or_default();
    let path = format!("{}/{}/{}/{}-{}{cls}.{ext}", p[0].replace('.', "/"), p[1], p[2], p[1], p[2]);
    safe_relative(&path)?;
    Ok((format!("{}:{}{cls}", p[0], p[1]), path))
}

impl VersionJson {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let v: VersionJson = serde_json::from_slice(bytes)?;
        check_file_name(&v.id)?;
        if v.main_class.is_empty() || v.main_class.contains(char::is_whitespace) || v.main_class.starts_with('-') {
            return Err(Error::invalid("The version file names no valid main class"));
        }
        if v.inherits_from.is_none() && (!v.downloads.contains_key("client") || v.asset_index.is_none()) {
            return Err(Error::invalid(format!("Minecraft {} is missing its client or asset information", v.id)));
        }
        Ok(v)
    }
    pub fn java(&self) -> JavaReq { self.java_version.clone().unwrap_or_default() }

    /// Combine a loader profile with the Minecraft version it builds on.
    pub fn merged_with(mut self, loader: VersionJson) -> Result<VersionJson> {
        if loader.inherits_from.as_deref() != Some(self.id.as_str()) {
            return Err(Error::invalid(format!("The loader is made for {}, not {}", loader.inherits_from.unwrap_or_default(), self.id)));
        }
        self.id = loader.id;
        self.main_class = loader.main_class;
        // Loader libraries come first so they win over Minecraft's copy of the same library.
        self.libraries = loader.libraries.into_iter().chain(self.libraries).collect();
        if let Some(extra) = loader.arguments {
            let a = self.arguments.get_or_insert_default();
            a.game.extend(extra.game);
            a.jvm.extend(extra.jvm);
        }
        Ok(self)
    }

    /// Libraries for this computer, with duplicates resolved in favour of the first occurrence.
    pub fn library_files(&self, env: &Env) -> Result<Vec<LibFile>> {
        let mut out: Vec<LibFile> = vec![];
        let mut push = |f: LibFile| if !out.iter().any(|o| o.key == f.key) { out.push(f) };
        for l in &self.libraries {
            if !allowed(&l.rules, env) { continue; }
            let (key, path) = maven_path(&l.name)?;
            let foreign = match env.arch { "arm64" => ["natives-windows", "natives-windows-x86"], "x86" => ["natives-windows", "natives-windows-arm64"], _ => ["natives-windows-x86", "natives-windows-arm64"] };
            if foreign.iter().any(|f| key.ends_with(&format!("-{f}"))) { continue; }
            if let Some(d) = &l.downloads {
                if let Some(a) = &d.artifact {
                    let rel = a.path.as_deref().unwrap_or(&path);
                    push(LibFile { key: key.clone(), rel: safe_relative(rel)?, url: a.url.clone(), expect: Expect::sha1(&a.sha1, Some(a.size)), unpack: None });
                }
                if let Some(c) = l.natives.get("windows") {
                    let c = c.replace("${arch}", if env.arch == "x86" { "32" } else { "64" });
                    if let Some(a) = d.classifiers.get(&c) {
                        let rel = a.path.clone().unwrap_or_else(|| path.replace(".jar", &format!("-{c}.jar")));
                        push(LibFile { key: format!("{key}-{c}"), rel: safe_relative(&rel)?, url: a.url.clone(), expect: Expect::sha1(&a.sha1, Some(a.size)), unpack: Some(l.extract.exclude.clone()) });
                    }
                }
            } else {
                let base = l.url.as_deref().unwrap_or("https://libraries.minecraft.net/").trim_end_matches('/');
                push(LibFile { key, rel: safe_relative(&path)?, url: format!("{base}/{path}"), expect: Expect { size: l.size, sha1: l.sha1.clone(), sha256: l.sha256.clone(), sha512: l.sha512.clone() }, unpack: None });
            }
        }
        Ok(out)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct AssetObject { pub hash: String, pub size: u64 }
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct AssetIndex { pub objects: BTreeMap<String, AssetObject>, pub r#virtual: bool, pub map_to_resources: bool }
impl AssetIndex {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let a: AssetIndex = serde_json::from_slice(bytes)?;
        if a.objects.values().any(|o| !is_sha1(&o.hash)) { return Err(Error::invalid("The asset list contains an invalid checksum")); }
        Ok(a)
    }
}

/// Resource-pack format of a release, for versions whose game files have not been downloaded yet.
pub fn known_resource_format(version: &str) -> Option<u32> {
    let p = num(version);
    if p.first() != Some(&1) { return None; }
    let (minor, patch) = (*p.get(1)?, p.get(2).copied().unwrap_or(0));
    Some(match (minor, patch) {
        (6..=8, _) => 1, (9..=10, _) => 2, (11..=12, _) => 3, (13..=14, _) => 4, (15, _) | (16, 0..=1) => 5, (16, _) => 6, (17, _) => 7, (18, _) => 8,
        (19, 0..=2) => 9, (19, 3) => 12, (19, _) => 13, (20, 0..=1) => 15, (20, 2) => 18, (20, 3..=4) => 22, (20, _) => 32,
        (21, 0..=1) => 34, (21, 2..=3) => 42, (21, 4) => 46, (21, 5) => 55, (21, 6) => 63, (21, 7..=8) => 64, (21, 9..=10) => 69, (21, 11) => 75,
        _ => return None,
    })
}
