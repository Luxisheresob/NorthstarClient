//! Lists the instances of the other launchers on this computer and, given a name, imports one into a temporary folder.
//! `cargo run -p northstar-core --example other_launchers -- "Name"`
use northstar_core::{content, jobs::JobCtx, migrate, net::Http, paths::Paths};
use std::sync::{Arc, RwLock};
fn main() {
    let t = std::time::Instant::now();
    let v = migrate::find(std::path::Path::new(&std::env::var_os("APPDATA").unwrap()));
    for f in &v { println!("{} | {} | {} {} | {} mods | {:?} MB | main {} worlds {} shots {} land {} MB | shared {} | {}", f.from, f.name, f.game, f.loader.label(), f.mods, f.memory_mb, f.sizes.main >> 20, f.sizes.worlds >> 20, f.sizes.screenshots >> 20, f.sizes.land >> 20, f.shared.is_some(), f.problem.clone().unwrap_or_default()); }
    println!("found in {:?}", t.elapsed());
    let mut a = std::env::args().skip(1);
    let (Some(from), Some(name)) = (a.next(), a.next()) else { return };
    let f = v.iter().find(|f| f.from == from && f.name == name).expect("no such instance");
    let dir = std::env::temp_dir().join(format!("northstar-import-{}", uuid::Uuid::new_v4()));
    let paths = Paths::at(dir.clone()).unwrap();
    let t = std::time::Instant::now();
    match migrate::bring(&Http::new(Arc::new(RwLock::new(Default::default()))), &paths, &[], f, migrate::Bring { land: false, ..Default::default() }, 4096, &JobCtx::default()) {
        Ok((p, notes)) => {
            let l = content::list(&paths, &p).unwrap();
            println!("{} | {} | {} | {} MB | {} items, {} from Modrinth, {} on | {:?}", p.name, p.game_version, p.loader.label(), p.memory_mb, l.len(), l.iter().filter(|i| i.project_id().is_some()).count(), l.iter().filter(|i| i.enabled).count(), t.elapsed());
            for n in notes { println!("- {n}"); }
            for e in std::fs::read_dir(p.game_dir(&paths)).unwrap().flatten() { print!("{}  ", e.file_name().to_string_lossy()); }
            println!();
        }
        Err(e) => println!("failed: {e}"),
    }
    let _ = std::fs::remove_dir_all(dir);
}