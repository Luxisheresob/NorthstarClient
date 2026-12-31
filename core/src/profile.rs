//! Profiles: isolated Minecraft instances, each in its own folder.
use crate::error::{Error, Result};
use crate::java::JavaChoice;
use crate::loaders::Loader;
use crate::paths::{Paths, copy_tree, now_unix, read_json, write_json};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    #[serde(default)] pub schema: u32,
    pub id: Uuid,
    pub name: String,
    pub game_version: String,
    #[serde(default)] pub snapshot: bool,
    #[serde(default)] pub loader: Loader,
    /// Only set when the player picked a folder other than the managed one.
    #[serde(default)] pub custom_dir: Option<PathBuf>,
    #[serde(default)] pub java: JavaChoice,
    pub memory_mb: u32,
    #[serde(default)] pub jvm_args: String,
    #[serde(default = "default_window")] pub window: (u32, u32),
    #[serde(default)] pub fullscreen: bool,
    #[serde(default)] pub created: i64,
    #[serde(default)] pub last_played: Option<i64>,
    #[serde(default)] pub play_seconds: u64,
    /// Game options chosen before Minecraft has created its own options file.
    #[serde(default)] pub pending_options: BTreeMap<String, String>,
    /// The last change of renderer, and how to undo it.
    #[serde(default)] pub renderer_trial: Option<crate::renderer::Trial>,
    /// Start the game with the in-game mod screen.
    #[serde(default)] pub companion: bool,
    /// Start the game with NorthstarClient's menu background and the button that swaps it.
    #[serde(default = "yes")] pub menu: bool,
    /// The player swapped to Minecraft's own background in the game.
    #[serde(default)] pub menu_plain: bool,
    /// Show the world up to 64 chunks away ("See the stars").
    #[serde(default)] pub stars: bool,
    /// With it, on servers: land that was visited stays in view.
    #[serde(default)] pub keep_land: bool,
    /// Time the player's own moves in the game ("Practice times"). On from the start. Saved under a new name, because the
    /// first test version wrote "off" for everyone.
    #[serde(default = "yes", rename = "practice_times")] pub practice: bool,
}
fn yes() -> bool { true }
fn default_window() -> (u32, u32) { (1280, 720) }

impl Profile {
    pub fn dir(&self, paths: &Paths) -> PathBuf { paths.profile(self.id) }
    /// The game folder: mods, configs, worlds, screenshots and logs of this profile only.
    pub fn game_dir(&self, paths: &Paths) -> PathBuf { self.custom_dir.clone().unwrap_or_else(|| self.dir(paths).join("game")) }
    pub fn backups(&self, paths: &Paths) -> PathBuf { self.dir(paths).join("backups") }
    pub fn options_file(&self, paths: &Paths) -> PathBuf { self.game_dir(paths).join("options.txt") }
}

pub fn check_name(name: &str) -> Result<String> {
    let n = name.trim();
    if n.is_empty() { return Err(Error::invalid("Give the profile a name")); }
    if n.chars().count() > 60 { return Err(Error::invalid("Profile names can be up to 60 characters")); }
    if n.chars().any(char::is_control) { return Err(Error::invalid("The name contains characters that can't be displayed")); }
    Ok(n.to_owned())
}

fn norm(p: &Path) -> String { p.canonicalize().unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().trim_start_matches(r"\\?\").trim_end_matches('\\').to_lowercase().replace('/', "\\") }
fn overlaps(a: &Path, b: &Path) -> bool { let (a, b) = (norm(a) + "\\", norm(b) + "\\"); a.starts_with(&b) || b.starts_with(&a) }

/// A custom folder must be empty and must not overlap another profile, NorthstarClient's data or `.minecraft`.
pub fn check_custom_dir(paths: &Paths, all: &[Profile], dir: &Path, me: Option<Uuid>) -> Result<()> {
    if !dir.is_absolute() || dir.parent().is_none() { return Err(Error::invalid("Choose a full folder path, not a drive")); }
    if overlaps(dir, &paths.root) { return Err(Error::invalid("Choose a folder outside NorthstarClient's own data folder")); }
    for k in ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)"] {
        if std::env::var_os(k).is_some_and(|w| overlaps(dir, Path::new(&w))) { return Err(Error::invalid("Windows protects that folder. Choose one in your own files")); }
    }
    if std::env::var_os("APPDATA").is_some_and(|a| overlaps(dir, &Path::new(&a).join(".minecraft"))) { return Err(Error::invalid("That overlaps the official launcher's .minecraft folder, which NorthstarClient leaves alone")); }
    if let Some(p) = all.iter().filter(|p| Some(p.id) != me).find(|p| overlaps(dir, &p.game_dir(paths))) { return Err(Error::invalid(format!("That folder overlaps the profile “{}”", p.name))); }
    if dir.exists() && fs::read_dir(dir).map_err(|e| Error::io("Could not open that folder", e))?.next().is_some() { return Err(Error::invalid("Choose an empty folder so nothing gets mixed up")); }
    Ok(())
}

pub struct NewProfile { pub name: String, pub game_version: String, pub snapshot: bool, pub loader: Loader, pub custom_dir: Option<PathBuf>, pub memory_mb: u32, pub jvm_args: String, pub window: (u32, u32), pub fullscreen: bool }

pub fn load_all(paths: &Paths) -> (Vec<Profile>, Vec<String>) {
    let (mut ok, mut bad) = (vec![], vec![]);
    for e in fs::read_dir(paths.profiles()).into_iter().flatten().flatten() {
        let f = e.path().join("profile.json");
        let Ok(id) = e.file_name().to_string_lossy().parse::<Uuid>() else { continue };
        if !f.exists() { continue; }
        match read_json::<Profile>(&f).or_else(|e| read_json::<Profile>(&f.with_extension("json.bak")).map_err(|_| e)) {
            Ok(mut p) => { p.id = id; ok.push(p) }
            Err(e) => bad.push(e.to_string()),
        }
    }
    ok.sort_by_key(|p| (std::cmp::Reverse(p.last_played.unwrap_or(p.created)), p.name.to_lowercase()));
    (ok, bad)
}

pub fn save(paths: &Paths, p: &Profile) -> Result<()> {
    let f = p.dir(paths).join("profile.json");
    if read_json::<Profile>(&f).is_ok() { let _ = fs::copy(&f, f.with_extension("json.bak")); }
    write_json(&f, p)
}

pub fn create(paths: &Paths, all: &[Profile], n: NewProfile) -> Result<Profile> {
    let name = unique_name(all, &check_name(&n.name)?);
    crate::paths::check_file_name(&n.game_version)?;
    crate::settings::validate_jvm_args(&n.jvm_args)?;
    if let Some(d) = &n.custom_dir { check_custom_dir(paths, all, d, None)?; }
    let p = Profile {
        schema: 1, id: Uuid::new_v4(), name, game_version: n.game_version, snapshot: n.snapshot, loader: n.loader, custom_dir: n.custom_dir, java: JavaChoice::Auto,
        memory_mb: crate::settings::clamp_memory(n.memory_mb, crate::sys::total_memory_mb()), jvm_args: n.jvm_args, window: n.window, fullscreen: n.fullscreen,
        created: now_unix(), last_played: None, play_seconds: 0, pending_options: BTreeMap::new(), renderer_trial: None, companion: false, menu: true, menu_plain: false, stars: false, keep_land: false, practice: true,
    };
    for d in ["mods", "config", "resourcepacks", "screenshots", "logs"] { fs::create_dir_all(p.game_dir(paths).join(d)).map_err(|e| Error::io("Could not create the profile folder", e))?; }
    save(paths, &p)?;
    Ok(p)
}
pub fn unique_name(all: &[Profile], want: &str) -> String {
    let taken = |n: &str| all.iter().any(|p| p.name.eq_ignore_ascii_case(n));
    if !taken(want) { return want.into(); }
    (2..).map(|i| format!("{want} ({i})")).find(|n| !taken(n)).unwrap()
}

/// Copies mods, configs, packs and options. Worlds only on request; screenshots and logs never.
pub fn duplicate(paths: &Paths, all: &[Profile], src: &Profile, name: &str, worlds: bool) -> Result<Profile> {
    let mut p = src.clone();
    p.id = Uuid::new_v4();
    p.name = unique_name(all, &check_name(name)?);
    (p.custom_dir, p.renderer_trial) = (None, None);
    (p.created, p.last_played, p.play_seconds) = (now_unix(), None, 0);
    let staging = paths.new_staging()?;
    let (from, to) = (src.game_dir(paths), staging.dir.join("new").join("game"));
    fs::create_dir_all(&to).map_err(|e| Error::io("Could not create the copy", e))?;
    let mut dirs = vec!["mods", "config", "resourcepacks", "shaderpacks"];
    if worlds { dirs.push("saves"); }
    for d in dirs { if from.join(d).is_dir() { copy_tree(&from.join(d), &to.join(d))?; } }
    for f in ["options.txt", "servers.dat"] { if from.join(f).is_file() { fs::copy(from.join(f), to.join(f)).map_err(|e| Error::io("Could not copy options", e))?; } }
    let content = src.dir(paths).join("content.json");
    if content.is_file() { fs::copy(content, staging.dir.join("new").join("content.json")).map_err(|e| Error::io("Could not copy the mod list", e))?; }
    write_json(&staging.dir.join("new").join("profile.json"), &p)?;
    fs::rename(staging.dir.join("new"), p.dir(paths)).map_err(|e| Error::io("Could not finish the copy", e))?;
    Ok(p)
}

#[derive(Debug, PartialEq, Eq)]
pub enum Removed { RecycleBin, Kept(PathBuf) }
/// Move a profile to the Windows recycle bin, or to NorthstarClient's `removed` folder if that fails.
/// A custom game folder is never touched.
pub fn delete(paths: &Paths, p: &Profile) -> Result<Removed> {
    let dir = p.dir(paths);
    if crate::launch::running_pid(paths, p.id).is_some() { return Err(Error::invalid("Close Minecraft before deleting this profile")); }
    if trash::delete(&dir).is_ok() && !dir.exists() { return Ok(Removed::RecycleBin); }
    let keep = paths.removed().join(format!("{}-{}", p.id, now_unix()));
    fs::create_dir_all(paths.removed()).and_then(|_| fs::rename(&dir, &keep)).map_err(|e| Error::io("Could not move the profile. Close programs that use its files", e))?;
    Ok(Removed::Kept(keep))
}
