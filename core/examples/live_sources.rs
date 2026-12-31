//! Manual check against the real services: `cargo run --example live_sources -- <empty folder>`
use northstar_core::{content::ContentKind, curated, gpu, jobs::{Cancel, JobCtx}, loaders::LoaderKind, modrinth::{Modrinth, Target}, net::Http, paths::Paths, renderer};
use std::sync::{Arc, RwLock};
fn main() -> northstar_core::Result<()> {
    if std::env::args().any(|a| a == gpu::PROBE_ARG) { println!("{}", serde_json::to_string(&gpu::probe_here()).unwrap()); return Ok(()); }
    let paths = Paths::at(std::env::args().nth(1).expect("data folder").into())?;
    let http = Http::new(Arc::new(RwLock::new(Default::default())));
    let (ctx, c) = (JobCtx::default(), Cancel::default());
    for game in ["26.4.1", "26.4", "26.1.2", "1.21.11", "1.20.1"] {
        let t = std::time::Instant::now();
        let l = curated::load(&http, &paths, game, false, &ctx)?;
        println!("{game}: {} entries ({} hidden, {} without Modrinth), changed {}, stale {:?}, {:.1}s; covers {:?}", l.entries.len(), l.entries.iter().filter(|e| e.hidden).count(), l.entries.iter().filter(|e| e.modrinth.is_none()).count(), l.changed, l.stale, t.elapsed().as_secs_f32(), l.games);
        let (l, _, note) = curated::load_with_projects(&http, &paths, game, false, &ctx)?;
        println!("  {} bring OneClient's settings menu, note {note:?}; PolyPlus listed: {}; e.g. {:?}", l.entries.iter().filter(|e| e.menu).count(), l.entries.iter().any(|e| e.name.contains("PolyPlus")), l.entries.iter().filter(|e| e.menu).take(5).map(|e| &e.name).collect::<Vec<_>>());
        let m = Modrinth { http: &http, cancel: &c };
        let ids: Vec<String> = l.entries.iter().filter_map(|e| e.modrinth.clone()).collect();
        let p = m.projects(&ids)?;
        let o = m.owners(&p.iter().map(|p| p.team.clone()).collect::<Vec<_>>())?;
        println!("  {} projects, {} owners; e.g. {:?}", p.len(), o.len(), p.first().map(|p| (&p.title, &p.license.id, o.get(&p.team))));
        for e in l.entries.iter().filter(|e| e.modrinth.is_none()).take(4) { println!("  official source only: {} {:?}", e.name, e.page()); }
        println!("  VulkanMod: {:?}", renderer::release_for(&m, game, LoaderKind::Fabric, &c)?.map(|v| v.version_number));
        let _ = Target { kind: ContentKind::Mod, game: game.into(), loader: LoaderKind::Fabric };
    }
    let p = gpu::probe(&std::env::current_exe().unwrap())?;
    println!("{p:#?}\n{:?}", p.support());
    Ok(())
}