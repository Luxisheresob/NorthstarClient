//! What makes Minecraft slow in one profile: missing speed mods, and settings that cost a lot. It only looks; the player decides.
use crate::content::{ContentItem, ContentKind, Provider};
use crate::loaders::LoaderKind;
use crate::options::Options;
use crate::profile::Profile;
use crate::renderer;

pub struct SpeedMod { pub project: &'static str, pub mod_id: &'static str, pub title: &'static str, pub about: &'static str }
/// Widely used, open source, and only about speed. All of them come from Modrinth, where their authors publish them.
pub const MODS: [SpeedMod; 6] = [
    SpeedMod { project: "AANobbMI", mod_id: "sodium", title: "Sodium", about: "Draws the world with much less work for the graphics card." },
    SpeedMod { project: "gvQqBUqZ", mod_id: "lithium", title: "Lithium", about: "Makes mobs, blocks and physics cheaper in your own worlds." },
    SpeedMod { project: "uXXizFIs", mod_id: "ferritecore", title: "FerriteCore", about: "Lowers the memory that Minecraft needs." },
    SpeedMod { project: "5ZwdcRci", mod_id: "immediatelyfast", title: "ImmediatelyFast", about: "Speeds up mobs, particles, text and the HUD." },
    SpeedMod { project: "NNAgCjsB", mod_id: "entityculling", title: "Entity Culling", about: "Skips mobs and chests that are hidden behind walls." },
    SpeedMod { project: "LQ3K71Q1", mod_id: "dynamic_fps", title: "Dynamic FPS", about: "Saves power while you are in another window." },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State { On, Off, Missing, /// It would clash with VulkanMod, which is on.
    NotWithVulkan }

/// Empty for a profile without a mod loader.
pub fn mods(p: &Profile, items: &[ContentItem]) -> Vec<(&'static SpeedMod, State)> {
    if p.loader.kind == LoaderKind::Vanilla { return vec![]; }
    let vulkan = renderer::vulkanmod(items).is_some_and(|v| v.enabled);
    MODS.iter().map(|m| {
        let mut mine = items.iter().filter(|i| i.kind == ContentKind::Mod && i.present && (i.is_from(Provider::Modrinth, m.project) || i.mod_id.as_deref() == Some(m.mod_id))).peekable();
        let state = if mine.peek().is_some() { if mine.any(|i| i.enabled) { State::On } else { State::Off } } else { State::Missing };
        (m, if vulkan && m.mod_id == "sodium" && state != State::On { State::NotWithVulkan } else { state })
    }).collect()
}

/// A setting that costs a lot, with the value that is offered instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Costly { Simulation { now: u32, to: u32 }, View { now: u32, to: u32 }, Stars, Memory { now: u32, to: u32 } }

pub fn settings(p: &Profile, o: &Options, mods: usize, total_mb: u64) -> Vec<Costly> {
    let n = |k: &str| o.get(k).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
    let mut v = vec![];
    if let now @ 13.. = n("simulationDistance") { v.push(Costly::Simulation { now, to: 10 }); }
    if let now @ 25.. = n("renderDistance") { v.push(Costly::View { now, to: 16 }); }
    if p.stars { v.push(Costly::Stars); }
    // Many mods in little memory: Java spends its time tidying up. Half of the computer's memory is never passed.
    if mods >= 40 && p.memory_mb < 6144 && total_mb >= 12_000 { v.push(Costly::Memory { now: p.memory_mb, to: 6144 }); }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    fn options(sim: u32, view: u32) -> Options { Options::parse(&format!("simulationDistance:{sim}\nrenderDistance:{view}\n")) }
    #[test]
    fn only_costly_settings_are_named() {
        let paths = crate::paths::Paths::at(std::env::temp_dir().join(format!("northstar-speed-{}", uuid::Uuid::new_v4()))).unwrap();
        let new = crate::profile::NewProfile { name: "A".into(), game_version: "1.21.4".into(), snapshot: false, loader: Default::default(), custom_dir: None, memory_mb: 2048, jvm_args: String::new(), window: (960, 540), fullscreen: false };
        let mut p = crate::profile::create(&paths, &[], new).unwrap();
        std::fs::remove_dir_all(&paths.root).unwrap();
        assert!(mods(&p, &[]).is_empty(), "nothing to add without a mod loader");
        p.loader.kind = LoaderKind::Fabric;
        assert!(mods(&p, &[]).iter().all(|m| m.1 == State::Missing));
        (p.memory_mb, p.stars) = (4096, false);
        assert!(settings(&p, &options(12, 24), 39, 32_000).is_empty());
        assert!(settings(&p, &Options::default(), 0, 32_000).is_empty());
        p.stars = true;
        assert_eq!(settings(&p, &options(32, 32), 50, 32_000), [Costly::Simulation { now: 32, to: 10 }, Costly::View { now: 32, to: 16 }, Costly::Stars, Costly::Memory { now: 4096, to: 6144 }]);
        // A small computer keeps its memory.
        assert_eq!(settings(&p, &options(8, 8), 50, 8_000), [Costly::Stars]);
    }
}