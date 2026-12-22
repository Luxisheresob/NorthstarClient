//! Developer check with the real game in demo mode: import an instance of another launcher and start the copy.
//! Not part of the app. The copy is deleted afterwards. Usage: live_import <data-dir> <launcher> <instance> <seconds>
use northstar_core::launch::{self, Extra, Session};
use northstar_core::{install, java, jobs::JobCtx, migrate, net::Http, options, paths::Paths, profile};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

fn main() -> northstar_core::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let (paths, http, ctx) = (Paths::at(a[1].clone().into())?, Http::new(Arc::new(RwLock::new(Default::default()))), JobCtx::default());
    let all = migrate::find(std::path::Path::new(&std::env::var_os("APPDATA").unwrap()));
    let f = all.iter().find(|f| f.from == a[2] && f.name == a[3]).expect("no such instance");
    let (mut p, notes) = migrate::bring(&http, &paths, &profile::load_all(&paths).0, f, migrate::Bring { worlds: false, screenshots: false, land: false }, 4096, &ctx)?;
    println!("{} {}, {} notes", p.game_version, p.loader.label(), notes.len());
    // Some instances ask for more than a test computer has free. Nobody should hear a test.
    p.memory_mb = p.memory_mb.min(6144);
    options::change(&paths, &mut p, &[("soundCategory_master".into(), Some("0.0".into())), ("fullscreen".into(), Some("false".into()))])?;
    let inst = install::install(&http, &paths, &p.game_version, &p.loader, 12, false, &ctx)?;
    let j = match java::pick(&p.java, &inst.version.java(), &java::detect(&paths)) { java::Pick::Ready(j, _) => j, java::Pick::Missing(m) => { println!("{m}"); java::install_runtime(&http, &paths, &inst.version.java().component, 12, &ctx)? } };
    let spec = launch::build_spec_with(&paths, &p, &inst, &j.exe(), &Session::demo_for_smoke_test(), "", &Extra { keep_out: true, ..Default::default() })?;
    launch::prepare(&paths, &inst, &spec)?;
    let run = launch::start(&paths, &p, &spec)?;
    let (pid, pp, g) = (run.pid, paths.clone(), p.game_dir(&paths));
    let w = std::thread::spawn(move || run.wait(&pp, &g));
    let log = || std::fs::read_to_string(p.game_dir(&paths).join("logs/latest.log")).unwrap_or_default();
    let t = Instant::now();
    let mut menu = None;
    while t.elapsed() < Duration::from_secs(a[4].parse().unwrap()) && !w.is_finished() {
        std::thread::sleep(Duration::from_millis(500));
        // The pictures of the interface are the last thing that is loaded before the title screen.
        if menu.is_none() && log().contains("textures/atlas/gui.png") { menu = Some(t.elapsed()); }
        if menu.is_some_and(|m| t.elapsed() > m + Duration::from_secs(12)) { break; }
    }
    let alive = !w.is_finished();
    println!("running {alive}, interface loaded after {menu:?}, {:?}", northstar_core::sys::sample_process(pid));
    if alive { launch::Running::kill_pid(&paths, p.id)?; }
    let e = w.join().unwrap();
    let l = log();
    println!("{}", l.lines().find(|l| l.contains("Loading ") && l.contains(" mods")).unwrap_or("no list of mods"));
    println!("errors in the log: {}", l.lines().filter(|l| l.contains("/ERROR]") || l.contains("/FATAL]")).count());
    if menu.is_none() { for x in l.lines().take(80) { println!("  | {}", x.chars().take(260).collect::<String>()); } }
    if !alive { println!("{:#?}", northstar_core::crash::diagnose(&paths, &p, e.code, e.crash_report.as_deref())); }
    std::thread::sleep(Duration::from_secs(1));
    std::fs::remove_dir_all(p.dir(&paths)).map_err(|e| northstar_core::Error::io("Could not delete the copy", e))
}