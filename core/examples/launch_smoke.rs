//! Developer check: install a real version and start it in Minecraft's own demo mode, then close it.
//! Not part of the app. Usage: launch_smoke <data-dir> <version> <vanilla|fabric|quilt> <seconds> [modrinth-slug...]
use northstar_core::content::{self, ContentKind};
use northstar_core::jobs::{Cancel, JobCtx};
use northstar_core::launch::{self, Session};
use northstar_core::loaders::{self, Loader, LoaderKind};
use northstar_core::modrinth::{self, Modrinth, Request, Target};
use northstar_core::net::Http;
use northstar_core::paths::Paths;
use northstar_core::{install, java, options, profile};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

fn main() {
    if let Err(e) = run() {
        eprintln!("FAILED: {e}");
        std::process::exit(1);
    }
}
fn run() -> northstar_core::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let paths = Paths::at(a[1].clone().into())?;
    northstar_core::logging::init(&paths.logs());
    let http = Http::new(Arc::new(RwLock::new(Default::default())));
    let cancel = Cancel::default();
    let kind = match a[3].as_str() { "fabric" => LoaderKind::Fabric, "quilt" => LoaderKind::Quilt, _ => LoaderKind::Vanilla };
    let loader = if kind == LoaderKind::Vanilla { Loader::default() } else {
        let v = loaders::versions(&http, kind, &a[2], &cancel)?;
        Loader { kind, version: loaders::recommended(&v).expect("loader available").version.clone() }
    };
    println!("profile: {} / {}", a[2], loader.label());
    let mut p = profile::create(&paths, &[], profile::NewProfile { name: format!("Smoke {}", a[2]), game_version: a[2].clone(), snapshot: false, loader: loader.clone(), custom_dir: None, memory_mb: 2048, jvm_args: String::new(), window: (960, 540), fullscreen: false })?;
    let ctx = Arc::new(JobCtx::default());
    if a.len() > 5 {
        let t = Target { kind: ContentKind::Mod, game: a[2].clone(), loader: kind };
        let req: Vec<Request> = a[5..].iter().map(|s| Request { project: s.clone(), version: None }).collect();
        let plan = modrinth::resolve(&Modrinth { http: &http, cancel: &cancel }, &t, &[], &req, &cancel)?;
        for i in &plan.install { println!("plan: {} {} ({:?})", i.project.title, i.version.version_number, i.reason); }
        println!("problems: {:?}", plan.problems);
        content::apply_plan(&http, &paths, &mut p, &plan, 4, &ctx)?;
    }
    options::change(&paths, &mut p, &[("renderDistance".into(), Some("6".into())), ("key_key.jump".into(), Some("key.keyboard.j".into())), ("soundCategory_master".into(), Some("0.0".into()))])?;
    let t = Instant::now();
    let inst = install::install(&http, &paths, &a[2], &loader, 12, false, &ctx)?;
    println!("installed in {:.1}s", t.elapsed().as_secs_f32());
    let req = inst.version.java();
    let home = match java::pick(&p.java, &req, &java::detect(&paths)) {
        java::Pick::Ready(j, note) => { println!("java: {} {note:?}", j.version); j }
        java::Pick::Missing(m) => { println!("{m} Installing {}", req.component); java::install_runtime(&http, &paths, &req.component, 12, &ctx)? }
    };
    options::seed(&paths, &mut p, install::jar_info(&inst.client_jar).map(|i| i.0))?;
    let spec = launch::build_spec(&paths, &p, &inst, &home.exe(), &Session::demo_for_smoke_test(), "")?;
    launch::prepare(&paths, &inst, &spec)?;
    println!("command: {}", spec.display().chars().take(700).collect::<String>());
    let run = launch::start(&paths, &p, &spec)?;
    let pid = run.pid;
    let secs: u64 = a[4].parse().unwrap();
    let (pp, id, game) = (paths.clone(), p.id, p.game_dir(&paths));
    let waiter = std::thread::spawn(move || run.wait(&pp, &game));
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(secs) && !waiter.is_finished() { std::thread::sleep(Duration::from_millis(500)); }
    let alive = !waiter.is_finished();
    println!("alive after {}s: {alive}, sample: {:?}", t.elapsed().as_secs(), northstar_core::sys::sample_process(pid));
    if alive { launch::Running::kill_pid(&paths, id)?; }
    let exit = waiter.join().unwrap();
    println!("exit: {exit:?}");
    let log = p.game_dir(&paths).join("logs/latest.log");
    for l in northstar_core::crash::read_tail(&log, 1 << 20).unwrap_or_default().lines().take(40) { println!("  | {l}"); }
    println!("options after run: renderDistance={:?} jump={:?}", options::load(&paths, &p).get("renderDistance"), options::load(&paths, &p).get("key_key.jump"));
    if !alive { println!("{:#?}", northstar_core::crash::diagnose(&paths, &p, exit.code, exit.crash_report.as_deref())); std::process::exit(2); }
    Ok(())
}
