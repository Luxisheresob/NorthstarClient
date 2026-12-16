//! Fabric and Quilt, through their public metadata services. Both describe a finished launch profile,
//! so no third-party installer has to be executed.
use crate::error::{Error, Result};
use crate::jobs::Cancel;
use crate::mojang::VersionJson;
use crate::net::{Http, Service};
use crate::paths::check_file_name;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LoaderKind { #[default] Vanilla, Fabric, Quilt }
impl LoaderKind {
    pub const ALL: [LoaderKind; 3] = [LoaderKind::Vanilla, LoaderKind::Fabric, LoaderKind::Quilt];
    pub fn name(self) -> &'static str { match self { LoaderKind::Vanilla => "No loader", LoaderKind::Fabric => "Fabric", LoaderKind::Quilt => "Quilt" } }
    /// Modrinth loader tags whose files run on this loader, best match first. Quilt also runs most Fabric mods.
    pub fn mod_tags(self) -> &'static [&'static str] { match self { LoaderKind::Vanilla => &[], LoaderKind::Fabric => &["fabric"], LoaderKind::Quilt => &["quilt", "fabric"] } }
    fn meta(self) -> Option<&'static str> {
        match self { LoaderKind::Vanilla => None, LoaderKind::Fabric => Some("https://meta.fabricmc.net/v2"), LoaderKind::Quilt => Some("https://meta.quiltmc.org/v3") }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Loader { pub kind: LoaderKind, #[serde(default)] pub version: String }
impl Loader {
    pub fn label(&self) -> String { if self.kind == LoaderKind::Vanilla { "Vanilla".into() } else { format!("{} {}", self.kind.name(), self.version) } }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoaderVersion { pub version: String, pub stable: bool }

#[derive(Deserialize)]
struct Entry { loader: EntryLoader }
#[derive(Deserialize)]
struct EntryLoader { version: String, #[serde(default)] stable: Option<bool> }

pub fn parse_versions(bytes: &[u8]) -> Result<Vec<LoaderVersion>> {
    let v: Vec<Entry> = serde_json::from_slice(bytes)?;
    let mut out: Vec<LoaderVersion> = v.into_iter().filter(|e| check_file_name(&e.loader.version).is_ok()).map(|e| {
        let looks_stable = !e.loader.version.contains("beta") && !e.loader.version.contains("alpha") && !e.loader.version.contains("-pre") && !e.loader.version.contains("-rc");
        LoaderVersion { stable: e.loader.stable.unwrap_or(looks_stable) || looks_stable, version: e.loader.version }
    }).collect();
    // Quilt's list is not sorted.
    out.sort_by_key(|v| std::cmp::Reverse(order(&v.version)));
    Ok(out)
}
/// Sort key: numbers first, then releases above their own pre-releases.
fn order(v: &str) -> (Vec<u64>, bool, Vec<u64>) {
    let v = v.split('+').next().unwrap_or(v);
    let (base, pre) = v.split_once('-').unwrap_or((v, ""));
    let nums = |s: &str| s.split(|c: char| !c.is_ascii_digit()).filter_map(|p| p.parse().ok()).collect::<Vec<u64>>();
    (nums(base), pre.is_empty(), nums(pre))
}
/// The newest stable version, or the newest of any kind when none is stable.
pub fn recommended(v: &[LoaderVersion]) -> Option<&LoaderVersion> { v.iter().find(|l| l.stable).or(v.first()) }

/// Loader versions available for a Minecraft version, newest first. Empty when it is not supported yet.
pub fn versions(http: &Http, kind: LoaderKind, game: &str, cancel: &Cancel) -> Result<Vec<LoaderVersion>> {
    let Some(meta) = kind.meta() else { return Ok(vec![]) };
    check_file_name(game)?;
    match http.get_bytes(Service::Loaders, &format!("{meta}/versions/loader/{}", esc(game)), 16 << 20, cancel) {
        Ok(b) => parse_versions(&b),
        Err(Error::Http { status: 400 | 404, .. }) => Ok(vec![]),
        Err(e) => Err(e),
    }
}
pub fn profile_json(http: &Http, loader: &Loader, game: &str, cancel: &Cancel) -> Result<(Vec<u8>, VersionJson)> {
    let meta = loader.kind.meta().ok_or_else(|| Error::invalid("This profile has no loader"))?;
    check_file_name(game)?;
    check_file_name(&loader.version)?;
    let b = http.get_bytes(Service::Loaders, &format!("{meta}/versions/loader/{}/{}/profile/json", esc(game), esc(&loader.version)), 4 << 20, cancel)?;
    let v = VersionJson::parse(&b)?;
    Ok((b, v))
}
fn esc(s: &str) -> String { url::form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>().replace('+', "%20") }
