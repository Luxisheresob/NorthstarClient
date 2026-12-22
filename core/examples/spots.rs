//! Lists the worlds and servers that the launcher offers for the real profiles on this computer. Only reads.
//! `cargo run -p northstar-core --example spots`
use northstar_core::{paths::Paths, profile, spots};
fn main() {
    let paths = Paths::discover().unwrap();
    for p in profile::load_all(&paths).0 {
        let t = std::time::Instant::now();
        let v = spots::list(&paths, &p);
        let n = |w: bool| v.iter().filter(|s| matches!(s.place, northstar_core::launch::Place::World(_)) == w).count();
        println!("{} {}: supported {}, {} worlds, {} servers, {} with a picture, newest {:?}, {:?}", p.game_version, p.loader.label(), spots::supported(&paths, &p), n(true), n(false), v.iter().filter(|s| s.icon != spots::Icon::None).count(), v.first().and_then(|s| s.played), t.elapsed());
    }
}