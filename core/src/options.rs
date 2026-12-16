//! Minecraft's own `options.txt` for one profile: presets, key binds, volumes and the resource-pack order.
//! Before the game has created the file, choices are kept in the profile and written at the first launch.
use crate::error::{Error, Result};
use crate::paths::{Paths, atomic_write, backup_file};
use crate::profile::{self, Profile};
use std::collections::BTreeMap;
use std::fs;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Options { lines: Vec<(String, String)> }
impl Options {
    pub fn parse(t: &str) -> Self { Options { lines: t.lines().filter_map(|l| l.split_once(':')).map(|(k, v)| (k.to_owned(), v.to_owned())).collect() } }
    pub fn get(&self, k: &str) -> Option<&str> { self.lines.iter().find(|l| l.0 == k).map(|l| l.1.as_str()) }
    pub fn set(&mut self, k: &str, v: Option<&str>) {
        match (self.lines.iter().position(|l| l.0 == k), v) { (Some(i), Some(v)) => self.lines[i].1 = v.into(), (Some(i), None) => { self.lines.remove(i); } (None, Some(v)) => self.lines.push((k.into(), v.into())), _ => {} }
    }
    pub fn render(&self) -> String { self.lines.iter().map(|(k, v)| format!("{k}:{v}\n")).collect() }
}

pub fn load(paths: &Paths, p: &Profile) -> Options {
    match fs::read(p.options_file(paths)) {
        Ok(b) => Options::parse(&String::from_utf8_lossy(&b)),
        Err(_) => Options { lines: p.pending_options.iter().map(|(k, v)| (k.clone(), v.clone())).collect() },
    }
}
pub fn exists(paths: &Paths, p: &Profile) -> bool { p.options_file(paths).is_file() }

/// Change several options at once. `None` removes an entry so Minecraft uses its own default again.
/// The previous file is backed up first.
pub fn change(paths: &Paths, p: &mut Profile, edits: &[(String, Option<String>)]) -> Result<()> {
    if crate::launch::running_pid(paths, p.id).is_some() { return Err(Error::invalid("Minecraft is running and would overwrite this change. Close the game first, or change it in-game.")); }
    for (k, v) in edits {
        let clean = |s: &str| !s.contains(['\n', '\r']);
        if k.is_empty() || k.contains(':') || !clean(k) || !v.as_deref().is_none_or(clean) { return Err(Error::invalid("That option value can't be stored")); }
    }
    let mut edits = edits.to_vec();
    // Since 1.21.11 a named graphics preset overrides the individual video options at start-up.
    if edits.iter().any(|(k, v)| v.is_some() && VIDEO.iter().any(|x| x.key == k)) { edits.push(("graphicsPreset".into(), Some("\"custom\"".into()))); }
    let f = p.options_file(paths);
    if f.is_file() {
        let mut o = load(paths, p);
        for (k, v) in &edits { o.set(k, v.as_deref()); }
        backup_file(&f, &p.backups(paths))?;
        atomic_write(&f, o.render().as_bytes())
    } else {
        for (k, v) in &edits { match v { Some(v) => { p.pending_options.insert(k.clone(), v.clone()); } None => { p.pending_options.remove(k.as_str()); } } }
        profile::save(paths, p)
    }
}

/// Called right before launch. Minecraft upgrades option files by their data version, so a new file has to
/// state one; without it, key binds would be misread.
pub fn seed(paths: &Paths, p: &mut Profile, data_version: Option<u32>) -> Result<()> {
    let f = p.options_file(paths);
    if f.is_file() || p.pending_options.is_empty() { return Ok(()); }
    let v = data_version.or_else(|| p.game_version.starts_with("1.13").then_some(1519));
    let mut o = Options::default();
    if let Some(v) = v { o.set("version", Some(&v.to_string())); }
    for (k, val) in &p.pending_options { if v.is_some() || !k.starts_with("key_") { o.set(k, Some(val)); } }
    atomic_write(&f, o.render().as_bytes())?;
    p.pending_options.clear();
    profile::save(paths, p)
}

fn old_names(p: &Profile) -> bool { p.game_version.strip_prefix("1.").and_then(|r| r.split('.').next()?.parse::<u32>().ok()).is_some_and(|m| m < 13) }
fn raw_packs(o: &Options, key: &str) -> Vec<String> { o.get(key).and_then(|v| serde_json::from_str(v).ok()).unwrap_or_default() }

/// Enabled packs in game order: later entries are applied on top of earlier ones.
pub fn active_packs(paths: &Paths, p: &Profile) -> Vec<String> {
    let o = load(paths, p);
    raw_packs(&o, "resourcePacks").into_iter().filter_map(|e| if old_names(p) { Some(e) } else { e.strip_prefix("file/").map(str::to_owned) }).collect()
}
/// `force`: packs for another version that the player chose to use anyway.
pub fn set_active_packs(paths: &Paths, p: &mut Profile, files: &[String], force: &[String]) -> Result<()> {
    let o = load(paths, p);
    let name = |f: &String| if old_names(p) { f.clone() } else { format!("file/{f}") };
    // Keep built-in entries such as "vanilla" and "fabric" where the game put them, below player packs.
    let mut all: Vec<String> = if old_names(p) { vec![] } else { raw_packs(&o, "resourcePacks").into_iter().filter(|e| !e.starts_with("file/")).collect() };
    all.extend(files.iter().map(name));
    let mut bad = raw_packs(&o, "incompatibleResourcePacks");
    bad.retain(|b| all.contains(b));
    for f in force.iter().filter(|f| files.contains(f)).map(name) { if !bad.contains(&f) { bad.push(f); } }
    change(paths, p, &[("resourcePacks".into(), Some(serde_json::to_string(&all)?)), ("incompatibleResourcePacks".into(), Some(serde_json::to_string(&bad)?))])
}

pub struct Preset { pub name: &'static str, pub about: &'static str, pub values: &'static [(&'static str, &'static str)] }
/// Every value is listed so it can be reviewed before it is applied. No frame-rate promises are made.
pub const PRESETS: [Preset; 3] = [
    Preset { name: "Balanced", about: "Moderate view distance with most effects on.", values: &[("renderDistance", "12"), ("simulationDistance", "10"), ("entityDistanceScaling", "1.0"), ("particles", "0"), ("entityShadows", "true"), ("biomeBlendRadius", "2"), ("mipmapLevels", "4"), ("maxFps", "120"), ("enableVsync", "true")] },
    Preset { name: "Smooth", about: "Less to draw and simulate, for slower computers or steadier frame times.", values: &[("renderDistance", "8"), ("simulationDistance", "5"), ("entityDistanceScaling", "0.75"), ("particles", "1"), ("entityShadows", "false"), ("biomeBlendRadius", "1"), ("mipmapLevels", "2"), ("maxFps", "260"), ("enableVsync", "false")] },
    Preset { name: "Visual", about: "A longer view and smoother colours. Needs a stronger graphics card and more memory.", values: &[("renderDistance", "20"), ("simulationDistance", "12"), ("entityDistanceScaling", "1.5"), ("particles", "0"), ("entityShadows", "true"), ("biomeBlendRadius", "5"), ("mipmapLevels", "4"), ("maxFps", "120"), ("enableVsync", "true")] },
];

pub enum Ui { Int(i64, i64, &'static str), Float(f64, f64), Percent, Bool, Choice(&'static [(&'static str, &'static str)]) }
pub struct Known { pub key: &'static str, pub label: &'static str, pub about: &'static str, pub default: &'static str, pub ui: Ui }
/// Options that have kept their name and format across modern releases.
pub const VIDEO: [Known; 9] = [
    Known { key: "renderDistance", label: "View distance", about: "How far you can see, in chunks of 16 blocks. The strongest influence on performance.", default: "12", ui: Ui::Int(2, 32, "chunks") },
    Known { key: "simulationDistance", label: "Simulation distance", about: "How far away mobs, crops and machines keep working in your own worlds. Minecraft 1.18 and newer.", default: "12", ui: Ui::Int(5, 32, "chunks") },
    Known { key: "maxFps", label: "Frame limit", about: "260 means unlimited.", default: "120", ui: Ui::Int(10, 260, "fps") },
    Known { key: "enableVsync", label: "VSync", about: "Matches frames to your monitor. Prevents tearing and adds a little input delay.", default: "true", ui: Ui::Bool },
    Known { key: "particles", label: "Particles", about: "Smoke, splashes and similar small effects.", default: "0", ui: Ui::Choice(&[("0", "All"), ("1", "Decreased"), ("2", "Minimal")]) },
    Known { key: "entityShadows", label: "Entity shadows", about: "Round shadows under mobs and items.", default: "true", ui: Ui::Bool },
    Known { key: "entityDistanceScaling", label: "Entity distance", about: "How far away mobs and items are drawn. 1 is normal.", default: "1.0", ui: Ui::Float(0.5, 5.0) },
    Known { key: "biomeBlendRadius", label: "Biome blend", about: "Softens grass and water colour changes between biomes.", default: "2", ui: Ui::Int(0, 7, "") },
    Known { key: "mipmapLevels", label: "Mipmap levels", about: "Smooths distant textures.", default: "4", ui: Ui::Int(0, 4, "") },
];
pub const AUDIO: [Known; 10] = [
    Known { key: "soundCategory_master", label: "Master volume", about: "Everything at once.", default: "1.0", ui: Ui::Percent },
    Known { key: "soundCategory_music", label: "Music", about: "Background music.", default: "1.0", ui: Ui::Percent },
    Known { key: "soundCategory_record", label: "Jukebox and note blocks", about: "", default: "1.0", ui: Ui::Percent },
    Known { key: "soundCategory_weather", label: "Weather", about: "Rain and thunder.", default: "1.0", ui: Ui::Percent },
    Known { key: "soundCategory_block", label: "Blocks", about: "", default: "1.0", ui: Ui::Percent },
    Known { key: "soundCategory_hostile", label: "Hostile creatures", about: "", default: "1.0", ui: Ui::Percent },
    Known { key: "soundCategory_neutral", label: "Friendly creatures", about: "", default: "1.0", ui: Ui::Percent },
    Known { key: "soundCategory_player", label: "Players", about: "", default: "1.0", ui: Ui::Percent },
    Known { key: "soundCategory_ambient", label: "Ambient and environment", about: "Cave sounds and similar.", default: "1.0", ui: Ui::Percent },
    Known { key: "soundCategory_voice", label: "Voice and speech", about: "", default: "1.0", ui: Ui::Percent },
];
pub const MOUSE: [Known; 4] = [
    Known { key: "mouseSensitivity", label: "Mouse sensitivity", about: "0.5 is Minecraft's 100%.", default: "0.5", ui: Ui::Float(0.0, 1.0) },
    Known { key: "autoJump", label: "Auto-jump", about: "Jump automatically when walking against a block.", default: "false", ui: Ui::Bool },
    Known { key: "toggleCrouch", label: "Toggle sneak", about: "Press once instead of holding the key.", default: "false", ui: Ui::Bool },
    Known { key: "toggleSprint", label: "Toggle sprint", about: "Press once instead of holding the key.", default: "false", ui: Ui::Bool },
];

/// (option suffix, label, default, group)
pub const KEYS: [(&str, &str, &str, &str); 34] = [
    ("key.forward", "Walk forward", "key.keyboard.w", "Movement"), ("key.left", "Strafe left", "key.keyboard.a", "Movement"), ("key.back", "Walk backward", "key.keyboard.s", "Movement"), ("key.right", "Strafe right", "key.keyboard.d", "Movement"),
    ("key.jump", "Jump", "key.keyboard.space", "Movement"), ("key.sneak", "Sneak", "key.keyboard.left.shift", "Movement"), ("key.sprint", "Sprint", "key.keyboard.left.control", "Movement"),
    ("key.attack", "Attack or destroy", "key.mouse.left", "Gameplay"), ("key.use", "Use item or place block", "key.mouse.right", "Gameplay"), ("key.pickItem", "Pick block", "key.mouse.middle", "Gameplay"),
    ("key.inventory", "Open inventory", "key.keyboard.e", "Inventory"), ("key.drop", "Drop item", "key.keyboard.q", "Inventory"), ("key.swapOffhand", "Swap with off hand", "key.keyboard.f", "Inventory"),
    ("key.hotbar.1", "Hotbar slot 1", "key.keyboard.1", "Inventory"), ("key.hotbar.2", "Hotbar slot 2", "key.keyboard.2", "Inventory"), ("key.hotbar.3", "Hotbar slot 3", "key.keyboard.3", "Inventory"), ("key.hotbar.4", "Hotbar slot 4", "key.keyboard.4", "Inventory"), ("key.hotbar.5", "Hotbar slot 5", "key.keyboard.5", "Inventory"),
    ("key.hotbar.6", "Hotbar slot 6", "key.keyboard.6", "Inventory"), ("key.hotbar.7", "Hotbar slot 7", "key.keyboard.7", "Inventory"), ("key.hotbar.8", "Hotbar slot 8", "key.keyboard.8", "Inventory"), ("key.hotbar.9", "Hotbar slot 9", "key.keyboard.9", "Inventory"),
    ("key.saveToolbarActivator", "Save hotbar (Creative)", "key.keyboard.c", "Inventory"), ("key.loadToolbarActivator", "Load hotbar (Creative)", "key.keyboard.x", "Inventory"),
    ("key.chat", "Open chat", "key.keyboard.t", "Multiplayer"), ("key.command", "Open command line", "key.keyboard.slash", "Multiplayer"), ("key.playerlist", "Show player list", "key.keyboard.tab", "Multiplayer"), ("key.socialInteractions", "Social interactions", "key.keyboard.p", "Multiplayer"),
    ("key.advancements", "Advancements", "key.keyboard.l", "Other"), ("key.screenshot", "Take screenshot", "key.keyboard.f2", "Other"), ("key.togglePerspective", "Change perspective", "key.keyboard.f5", "Other"), ("key.fullscreen", "Toggle full screen", "key.keyboard.f11", "Other"),
    ("key.smoothCamera", "Cinematic camera", "key.keyboard.unknown", "Other"), ("key.spectatorOutlines", "Highlight players (Spectator)", "key.keyboard.unknown", "Other"),
];
/// Key binds use readable names since 1.13; older versions store numbers that NorthstarClient does not edit.
pub fn keys_supported(p: &Profile) -> bool { !old_names(p) }
pub fn pretty_key(k: &str) -> String {
    let Some(r) = k.strip_prefix("key.keyboard.") else { return match k { "key.mouse.left" => "Left mouse".into(), "key.mouse.right" => "Right mouse".into(), "key.mouse.middle" => "Middle mouse".into(), o => o.strip_prefix("key.mouse.").map(|n| format!("Mouse {n}")).unwrap_or_else(|| o.into()) } };
    if r == "unknown" { return "Not set".into(); }
    r.split('.').map(|w| { let mut c = w.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }).collect::<Vec<_>>().join(" ")
}
/// Actions that share a key, including binds added by mods.
pub fn key_conflicts(o: &Options) -> BTreeMap<String, Vec<String>> {
    let mut by: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let known = KEYS.iter().map(|k| (k.1.to_owned(), o.get(&format!("key_{}", k.0)).unwrap_or(k.2).to_owned()));
    let extra = o.lines.iter().filter(|(k, _)| k.starts_with("key_") && !KEYS.iter().any(|x| k[4..] == *x.0)).map(|(k, v)| (k[4..].to_owned(), v.clone()));
    for (label, key) in known.chain(extra) { if key != "key.keyboard.unknown" { by.entry(key).or_default().push(label); } }
    by.retain(|_, v| v.len() > 1);
    by
}
