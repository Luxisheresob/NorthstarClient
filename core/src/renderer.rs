//! The renderer of one profile: Minecraft's own, or VulkanMod as an experiment that can be undone.
//! Nothing here ever touches a profile other than the one it is given.
use crate::content::{self, ContentItem, ContentKind, Manifest, Provider};
use crate::error::{Error, Result};
use crate::gpu::Support;
use crate::jobs::{Cancel, JobCtx};
use crate::launch::Exit;
use crate::loaders::LoaderKind;
use crate::modrinth::{self, Catalogue, Request, Target, Version};
use crate::net::Http;
use crate::options;
use crate::paths::{Paths, check_file_name, now_unix, read_json, write_json};
use crate::profile::{self, Profile};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use uuid::Uuid;

/// VulkanMod's project on Modrinth, where its author publishes it.
pub const VULKANMOD: &str = "JYQhtZtO";
const MOD_ID: &str = "vulkanmod";
/// A start that lasts this long counts as working.
const PROVEN_AFTER: u64 = 180;

/// A renderer that was switched on and has not proven itself yet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trial { pub renderer: String, pub snapshot: String, pub at: i64, #[serde(default)] pub proven: bool }

/// Minecraft 26.2 and newer can draw with OpenGL or Vulkan by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphicsApi { Default, OpenGl, Vulkan }
impl GraphicsApi {
    pub const ALL: [GraphicsApi; 3] = [GraphicsApi::Default, GraphicsApi::OpenGl, GraphicsApi::Vulkan];
    pub const KEY: &str = "preferredGraphicsBackend";
    fn value(self) -> &'static str { match self { GraphicsApi::Default => "\"default\"", GraphicsApi::OpenGl => "\"opengl\"", GraphicsApi::Vulkan => "\"vulkan\"" } }
    pub fn label(self) -> &'static str { match self { GraphicsApi::Default => "Minecraft decides", GraphicsApi::OpenGl => "OpenGL", GraphicsApi::Vulkan => "Vulkan" } }
}
pub fn has_graphics_api(game: &str) -> bool {
    let n: Vec<u32> = game.split(['-', ' ']).next().unwrap_or("").split('.').map_while(|p| p.parse().ok()).collect();
    matches!(n[..], [a, b, ..] if a > 26 || a == 26 && b >= 2)
}
pub fn graphics_api(paths: &Paths, p: &Profile) -> GraphicsApi {
    match options::load(paths, p).get(GraphicsApi::KEY).map(|v| v.trim_matches('"')) { Some("opengl") => GraphicsApi::OpenGl, Some("vulkan") => GraphicsApi::Vulkan, _ => GraphicsApi::Default }
}

pub fn vulkanmod(items: &[ContentItem]) -> Option<&ContentItem> { items.iter().find(|i| i.kind == ContentKind::Mod && i.present && (i.is_from(Provider::Modrinth, VULKANMOD) || i.mod_id.as_deref() == Some(MOD_ID))) }

/// What draws the world in this profile, in words for the player and for crash summaries.
pub fn describe(paths: &Paths, p: &Profile, items: &[ContentItem]) -> String {
    if let Some(v) = vulkanmod(items).filter(|v| v.enabled) { return format!("VulkanMod {}", v.version); }
    let base = if has_graphics_api(&p.game_version) { match graphics_api(paths, p) { GraphicsApi::Vulkan => "Minecraft's renderer with Vulkan", GraphicsApi::OpenGl => "Minecraft's renderer with OpenGL", GraphicsApi::Default => "Minecraft's renderer" } } else { "Minecraft's renderer with OpenGL" };
    let other = items.iter().find(|i| i.kind == ContentKind::Mod && i.enabled && i.present && content::report_of(&content::path_of(paths, p, i), i.kind).and_then(|r| r.mod_meta).is_some_and(|m| m.renderer));
    match other { Some(o) => format!("{base}, extended by {}", o.title), None => base.into() }
}

/// Result of the checks before VulkanMod is offered for a profile.
#[derive(Clone, Debug)]
pub struct Check {
    /// The release that matches this exact Minecraft version and loader.
    pub version: Option<Version>,
    pub gpu: Support,
    /// Reasons that rule it out completely.
    pub blockers: Vec<String>,
    /// Mods that would be switched off, with the reason.
    pub conflicts: Vec<(Uuid, String, String)>,
    /// Mods nobody has made a statement about. They are not known to work.
    pub unverified: Vec<String>,
}
impl Check { pub fn possible(&self) -> bool { self.blockers.is_empty() && self.version.is_some() } }

pub fn check(cat: &dyn Catalogue, paths: &Paths, p: &Profile, gpu: Support) -> Result<Check> {
    let mut c = Check { version: None, gpu, blockers: vec![], conflicts: vec![], unverified: vec![] };
    if let Support::Missing(m) = &c.gpu { c.blockers.push(m.clone()); }
    let t = Target { kind: ContentKind::Mod, game: p.game_version.clone(), loader: p.loader.kind };
    if p.loader.kind == LoaderKind::Vanilla { c.blockers.push("VulkanMod is a Fabric mod, and this profile has no mod loader.".into()); return Ok(c); }
    // Only a release for this exact version counts. An older one is never offered instead.
    c.version = modrinth::best(&cat.versions(VULKANMOD, &t)?, &t).cloned();
    let Some(v) = &c.version else { c.blockers.push(format!("VulkanMod has no release for {}. NorthstarClient does not install one that was made for another version.", t.label())); return Ok(c) };

    let items: Vec<ContentItem> = content::list(paths, p)?.into_iter().filter(|i| i.kind == ContentKind::Mod && i.enabled && i.present && i.mod_id.as_deref() != Some(MOD_ID)).collect();
    let metas: Vec<_> = items.iter().map(|i| content::report_of(&content::path_of(paths, p, i), i.kind).and_then(|r| r.mod_meta)).collect();
    let number = v.version_number.split('+').next().unwrap_or("");
    let mut off: Vec<String> = vec![];
    let mut why: Vec<Option<String>> = items.iter().zip(&metas).map(|(i, m)| {
        if m.as_ref().is_some_and(|m| m.renderer) { return Some("It replaces the renderer too, and only one mod can do that".to_owned()); }
        if m.as_ref().is_some_and(|m| m.breaks.iter().any(|(id, r)| id == MOD_ID && content::version_in(r, number) != Some(false))) || i.incompatible.iter().any(|x| x == VULKANMOD) { return Some("Its author says it does not run with VulkanMod".into()); }
        (i.mod_id.as_deref() == Some("iris")).then(|| "Its shaders are written for OpenGL".to_owned())
    }).collect();
    for (w, m) in why.iter().zip(&metas) { if let (Some(_), Some(m)) = (w, m) { off.push(m.id.clone()); } }
    // Whatever needs a mod that is switched off can't stay on either.
    loop {
        let before = off.len();
        for n in 0..items.len() {
            let Some(m) = metas[n].as_ref().filter(|_| why[n].is_none()) else { continue };
            if let Some(d) = m.depends.iter().find(|d| off.contains(d)) {
                let name = metas.iter().flatten().find(|x| &x.id == d).map(|x| x.name.clone()).unwrap_or_else(|| d.clone());
                why[n] = Some(format!("It needs {name}"));
                off.push(m.id.clone());
            }
        }
        if off.len() == before { break; }
    }
    for (i, w) in items.iter().zip(why) { match w { Some(w) => c.conflicts.push((i.id, i.title.clone(), w)), None => c.unverified.push(i.title.clone()) } }
    Ok(c)
}

/// Install VulkanMod into this profile as one step that can be undone. A failure puts everything back.
pub fn enable(http: &Http, cat: &dyn Catalogue, paths: &Paths, p: &mut Profile, c: &Check, threads: usize, ctx: &JobCtx) -> Result<()> {
    let Some(v) = c.version.as_ref().filter(|_| c.blockers.is_empty()) else { return Err(Error::Invalid(c.blockers.join(" "))) };
    ctx.stage("Saving the current state", 0, 0);
    let snap = snapshot(paths, p)?;
    let res = (|| {
        let items = content::list(paths, p)?;
        let t = Target { kind: ContentKind::Mod, game: p.game_version.clone(), loader: p.loader.kind };
        let mut plan = modrinth::resolve(cat, &t, &items, &[Request { project: VULKANMOD.into(), version: Some(v.id.clone()) }], &ctx.cancel)?;
        plan.disable = c.conflicts.iter().map(|(id, n, _)| (*id, n.clone())).collect();
        // It is here already when it was only switched off.
        if let Some(i) = vulkanmod(&items).filter(|i| !i.enabled && plan.install.is_empty()) { plan.enable.push((i.id, i.title.clone())); }
        content::apply_plan(http, paths, p, &plan, threads, ctx)?;
        ctx.stage("Checking the result", 0, 0);
        let now = content::list(paths, p)?;
        let vk = vulkanmod(&now).filter(|i| i.enabled).ok_or_else(|| Error::invalid("VulkanMod is not active after the installation"))?;
        if let Some(x) = vk.conflicts.first() { return Err(Error::Invalid(x.clone())); }
        ctx.check()
    })();
    if let Err(e) = res { restore(paths, p, &snap)?; return Err(e); }
    p.renderer_trial = Some(Trial { renderer: format!("VulkanMod {}", v.version_number), snapshot: snap, at: now_unix(), proven: false });
    profile::save(paths, p)
}

/// Choose Minecraft's own graphics API. Also undoable.
pub fn set_graphics_api(paths: &Paths, p: &mut Profile, a: GraphicsApi) -> Result<()> {
    if !has_graphics_api(&p.game_version) { return Err(Error::invalid("This Minecraft version always uses OpenGL")); }
    let snap = snapshot(paths, p)?;
    options::change(paths, p, &[(GraphicsApi::KEY.into(), (a != GraphicsApi::Default).then(|| a.value().to_owned()))])?;
    p.renderer_trial = Some(Trial { renderer: format!("Minecraft's renderer: {}", a.label()), snapshot: snap, at: now_unix(), proven: false });
    profile::save(paths, p)
}

/// Called when the game has closed. A clean or long session proves the renderer; a quick crash does not.
pub fn after_exit(p: &mut Profile, e: &Exit) { if let Some(t) = &mut p.renderer_trial { if !e.crashed() || e.seconds >= PROVEN_AFTER { t.proven = true; } } }

#[derive(Serialize, Deserialize)]
struct Snapshot { created: i64, mods: Manifest, graphics_api: Option<String> }

/// Keep the mod files, their on/off state and the graphics API. Files are linked where the drive allows it.
pub fn snapshot(paths: &Paths, p: &Profile) -> Result<String> {
    if crate::launch::running_pid(paths, p.id).is_some() { return Err(Error::invalid("Close Minecraft first. It has these files open.")); }
    let name = format!("renderer-{}", time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000);
    let dir = p.backups(paths).join(&name);
    copy_files(&p.game_dir(paths).join("mods"), &dir.join("mods"))?;
    let mut mods = content::manifest(paths, p)?;
    mods.items.retain(|i| i.kind == ContentKind::Mod);
    write_json(&dir.join("snapshot.json"), &Snapshot { created: now_unix(), mods, graphics_api: options::load(paths, p).get(GraphicsApi::KEY).map(str::to_owned) })?;
    Ok(name)
}
/// Bring back the mod list and renderer of a snapshot. What is there now moves to the profile's backups.
pub fn restore(paths: &Paths, p: &mut Profile, name: &str) -> Result<()> {
    check_file_name(name)?;
    if crate::launch::running_pid(paths, p.id).is_some() { return Err(Error::invalid("Close Minecraft first. It has these files open.")); }
    let dir = p.backups(paths).join(name);
    let s: Snapshot = read_json(&dir.join("snapshot.json"))?;
    let mods = p.game_dir(paths).join("mods");
    let fresh = p.backups(paths).join(format!("{name}-restoring"));
    let _ = fs::remove_dir_all(&fresh);
    copy_files(&dir.join("mods"), &fresh)?;
    let old = p.backups(paths).join(format!("before-undo-{}", time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000));
    let busy = |e| Error::io("Could not put the mods back. Close programs that use the mods folder", e);
    if mods.exists() { fs::rename(&mods, &old).map_err(busy)?; }
    if let Err(e) = fs::rename(&fresh, &mods) { let _ = fs::rename(&old, &mods); return Err(busy(e)); }
    let mut m = content::manifest(paths, p)?;
    m.items.retain(|i| i.kind != ContentKind::Mod);
    m.items.extend(s.mods.items);
    content::save_manifest(paths, p, &m)?;
    if options::load(paths, p).get(GraphicsApi::KEY) != s.graphics_api.as_deref() { options::change(paths, p, &[(GraphicsApi::KEY.into(), s.graphics_api)])?; }
    p.renderer_trial = None;
    profile::save(paths, p)
}
fn copy_files(from: &Path, to: &Path) -> Result<()> {
    let io = |e| Error::io("Could not copy the mod files", e);
    fs::create_dir_all(to).map_err(io)?;
    for e in fs::read_dir(from).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_file())) {
        let d = to.join(e.file_name());
        fs::hard_link(e.path(), &d).or_else(|_| fs::copy(e.path(), &d).map(drop)).map_err(io)?;
    }
    Ok(())
}
/// Convenience for screens that only need to know whether a release exists.
pub fn release_for(cat: &dyn Catalogue, game: &str, loader: LoaderKind, cancel: &Cancel) -> Result<Option<Version>> {
    cancel.check()?;
    let t = Target { kind: ContentKind::Mod, game: game.into(), loader };
    Ok(modrinth::best(&cat.versions(VULKANMOD, &t)?, &t).cloned())
}
