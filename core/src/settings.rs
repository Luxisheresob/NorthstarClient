//! Launcher-wide settings. Everything optional is off unless the launcher cannot do its job without it, except the Discord status and the player badge.
use crate::error::{Error, Result};
use crate::sys;
use serde::{Deserialize, Serialize};

pub const MIN_MEMORY_MB: u32 = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Contrast { System, Standard, High }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Motion { System, Full, Reduced }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AfterLaunch { KeepOpen, Minimize }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Privacy {
    /// Browse and download from Modrinth. Only used when Discover or update checks need it.
    pub modrinth: bool,
    /// Load project icons from Modrinth's image server.
    pub images: bool,
    /// Ask Modrinth for mod updates when a profile opens (sends file checksums only).
    pub auto_mod_updates: bool,
    /// Read OneClient's public list of mods on GitHub when that source is opened.
    pub curated: bool,
    /// Ask the project's release endpoint for launcher updates.
    pub update_checks: bool,
    /// Allow requests to the access service, if the build has one. Only used when the player presses a button there.
    pub access: bool,
    /// Show others on a server that this player uses NorthstarClient, and look up who else does. On from the start, and the
    /// player is told. Saved under a new name, because earlier versions wrote "off" for everyone before there was a choice.
    #[serde(rename = "player_badge")]
    pub badges: bool,
    /// Show "Playing NorthstarClient" in the player's Discord profile, through the Discord app on this computer. On from the start.
    pub discord: bool,
}
impl Default for Privacy {
    fn default() -> Self { Privacy { modrinth: true, images: true, auto_mod_updates: false, curated: true, update_checks: false, access: true, badges: true, discord: true } }
}
impl Privacy {
    pub fn all_off() -> Self { Privacy { modrinth: false, images: false, auto_mod_updates: false, curated: false, update_checks: false, access: false, badges: false, discord: false } }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub schema: u32,
    // Game defaults, copied into new profiles
    pub memory_mb: u32,
    pub jvm_args: String,
    pub window: (u32, u32),
    pub fullscreen: bool,
    pub show_snapshots: bool,
    pub after_launch: AfterLaunch,
    // Interface
    pub contrast: Contrast,
    pub motion: Motion,
    pub text_scale: f32,
    pub show_activity: bool,
    pub show_monitor: bool,
    /// Close the game process to other programs, so that they can't put code into it.
    pub keep_out: bool,
    // Advanced
    pub parallel_downloads: u32,
    /// A different Microsoft app registration to sign in with. Empty uses the one that belongs to NorthstarClient.
    pub msa_client_id: String,
    pub deferred_update: Option<String>,
    pub selected_profile: Option<uuid::Uuid>,
    /// The player has seen that the badge is on, or has used its switch.
    pub badge_asked: bool,
    /// The player has answered whether to look for new versions of the launcher.
    pub update_asked: bool,
    pub privacy: Privacy,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            schema: 1, memory_mb: default_memory_mb(sys::total_memory_mb()), jvm_args: String::new(), window: (1280, 720), fullscreen: false,
            show_snapshots: false, after_launch: AfterLaunch::KeepOpen, contrast: Contrast::System, motion: Motion::System, text_scale: 1.0,
            show_activity: true, show_monitor: true, keep_out: true, parallel_downloads: 8, msa_client_id: String::new(), deferred_update: None, selected_profile: None, badge_asked: false, update_asked: false,
            privacy: Privacy::default(),
        }
    }
}

impl Settings {
    /// The app registration that signs people in. It is not a secret.
    pub fn client_id(&self) -> String { if self.msa_client_id.trim().is_empty() { crate::account::APP_ID.into() } else { self.msa_client_id.clone() } }
    /// Bring hand-edited or outdated values back into their safe ranges.
    pub fn sanitize(&mut self) {
        self.memory_mb = clamp_memory(self.memory_mb, sys::total_memory_mb());
        self.window = (self.window.0.clamp(640, 7680), self.window.1.clamp(480, 4320));
        self.parallel_downloads = self.parallel_downloads.clamp(1, 16);
        self.text_scale = if self.text_scale.is_finite() { self.text_scale.clamp(0.85, 1.6) } else { 1.0 };
        // Whoever had switched off everything optional before the badge came did not want this either.
        if !self.badge_asked && (Privacy { badges: false, ..self.privacy.clone() }) == Privacy::all_off() { self.privacy.badges = false; }
        if validate_jvm_args(&self.jvm_args).is_err() { self.jvm_args.clear(); }
    }
}

/// A quarter of the computer's memory, between 2 and 4 GB.
pub fn default_memory_mb(total: u64) -> u32 { clamp_memory(((total / 4) as u32).clamp(2048, 4096) / 512 * 512, total) }
/// Always leave at least 2 GB (or half on small machines) for Windows and other programs.
pub fn max_memory_mb(total: u64) -> u32 {
    let t = total as u32;
    t.saturating_sub(2048).max(t / 2).clamp(MIN_MEMORY_MB, 32 * 1024)
}
pub fn clamp_memory(mb: u32, total: u64) -> u32 { mb.clamp(MIN_MEMORY_MB, max_memory_mb(total)) }

/// Split a JVM argument line, honouring double quotes, and refuse options that NorthstarClient controls or
/// that would load extra code into the game.
pub fn validate_jvm_args(line: &str) -> Result<Vec<String>> {
    let mut out = Vec::new();
    let (mut cur, mut quoted, mut any) = (String::new(), false, false);
    for c in line.chars() {
        match c {
            '"' => { quoted = !quoted; any = true; }
            c if c.is_control() => return Err(Error::invalid("JVM arguments must be on one line without control characters")),
            ' ' if !quoted => { if any { out.push(std::mem::take(&mut cur)); any = false; } }
            c => { cur.push(c); any = true; }
        }
    }
    if quoted { return Err(Error::invalid("There is a quotation mark without a partner")); }
    if any { out.push(cur); }
    for a in &out {
        let l = a.to_ascii_lowercase();
        let why = if !a.starts_with('-') { "every argument has to start with “-”" }
            else if l.starts_with("-xmx") || l.starts_with("-xms") { "use the memory setting for this" }
            else if l.starts_with("-javaagent") || l.starts_with("-agentlib") || l.starts_with("-agentpath") || l.starts_with("-xbootclasspath") { "loading extra code into the game is not supported" }
            else if ["-xrun", "--patch-module", "--upgrade-module-path", "-djava.system.class.loader", "-dfabric.addmods", "-dfabric.modsfolder", "-dfabric.gamejarpath", "-dloader.addmods", "-dloader.modsdir", "-dloader.gamejarpath", "-xx:-disableattachmechanism", "-xx:+enabledynamicagentloading"].iter().any(|x| l.starts_with(x)) { "it would let code into the game that NorthstarClient has not looked at" }
            else if l == "-cp" || l == "-classpath" || l.starts_with("--class-path") || l == "-jar" || l == "-m" || l.starts_with("--module") && !l.starts_with("--module-path") { "NorthstarClient sets this itself" }
            else if l.starts_with("-xx:onoutofmemoryerror") || l.starts_with("-xx:onerror") || l.starts_with("-xx:flags=") || l.starts_with("-xx:vmoptionsfile") { "running other programs or option files is not supported" }
            else if l.starts_with("-djava.library.path") || l.starts_with("-dlog4j") { "NorthstarClient sets this itself" }
            else { continue };
        return Err(Error::invalid(format!("“{a}” can't be used: {why}")));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn memory_bounds() {
        assert_eq!(default_memory_mb(32000), 4096);
        assert_eq!(default_memory_mb(8000), 2048);
        assert_eq!(clamp_memory(99999, 16384), 14336);
        assert_eq!(clamp_memory(1, 16384), 1024);
        assert!(max_memory_mb(2048) >= MIN_MEMORY_MB);
    }
    #[test]
    fn jvm_argument_rules() {
        assert_eq!(validate_jvm_args(r#" -XX:+UseZGC  -Dname="two words" "#).unwrap(), ["-XX:+UseZGC", "-Dname=two words"]);
        assert!(validate_jvm_args("").unwrap().is_empty());
        for bad in ["-Xmx8G", "-javaagent:x.jar", "-cp a", "foo", "-Da=\"b", "-XX:OnError=calc", "-Dlog4j2.formatMsgNoLookups=false", "-Dfabric.addMods=x.jar", "-XX:-DisableAttachMechanism"] {
            assert!(validate_jvm_args(bad).is_err(), "{bad}");
        }
    }
    #[test]
    fn the_badge_is_on_unless_everything_was_off() {
        let read = |v: serde_json::Value| { let mut s: Settings = serde_json::from_value(v).unwrap(); s.sanitize(); s.privacy.badges };
        let off = serde_json::json!({"modrinth": false, "images": false, "auto_mod_updates": false, "curated": false, "update_checks": false, "access": false, "badges": false, "discord": false});
        assert!(read(serde_json::json!({})) && read(serde_json::json!({"privacy": {"badges": false, "discord": false}})), "nobody could choose before");
        assert!(!read(serde_json::json!({"privacy": off})), "all of it was switched off");
        assert!(!read(serde_json::json!({"badge_asked": true, "privacy": {"player_badge": false}})), "a choice is kept");
    }
    #[test]
    fn telemetry_is_off_by_default() {
        let p = Privacy::default();
        assert!(!p.update_checks && !p.auto_mod_updates);
        for s in [crate::net::Service::ModrinthImages, crate::net::Service::CuratedList, crate::net::Service::LauncherUpdates, crate::net::Service::Badges] { assert!(!s.enabled(&Privacy::all_off())); }
    }
}
