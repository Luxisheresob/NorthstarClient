//! Developer check, not part of the app. Run it only through `tools/quiet-run.ps1`, which keeps the game off the screen.
//!   live_renderer vulkan <data-dir> <version>   install VulkanMod, start the demo with it, then undo it
//!   live_renderer bench <data-dir> <version>    create the demo world, then benchmark it with OpenGL and Vulkan
use northstar_core::content::{self, ContentKind};
use northstar_core::jobs::JobCtx;
use northstar_core::launch::{self, Extra, Running, Session};
use northstar_core::loaders::{self, Loader, LoaderKind};
use northstar_core::modrinth::{self, Modrinth, Request, Target};
use northstar_core::net::Http;
use northstar_core::paths::Paths;
use northstar_core::profile::{self, Profile};
use northstar_core::renderer::{self, GraphicsApi};
use northstar_core::{bench, gpu, install, java, options};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

type R<T> = northstar_core::Result<T>;

#[link(name = "user32")]
unsafe extern "system" {
    fn EnumWindows(f: extern "system" fn(isize, *mut (u32, isize)) -> i32, d: *mut (u32, isize)) -> i32;
    fn GetWindowThreadProcessId(h: isize, pid: *mut u32) -> u32;
    fn IsWindowVisible(h: isize) -> i32;
    fn PostMessageW(h: isize, m: u32, w: usize, l: isize) -> i32;
}
extern "system" fn look(h: isize, d: *mut (u32, isize)) -> i32 {
    // SAFETY: `d` points to the tuple in `window`, which outlives the enumeration.
    unsafe { let mut p = 0; GetWindowThreadProcessId(h, &mut p); if p == (*d).0 && IsWindowVisible(h) != 0 { (*d).1 = h; return 0; } }
    1
}
fn window(pid: u32) -> isize { let mut d = (pid, 0); unsafe { EnumWindows(look, &mut d) }; d.1 }
fn press(pid: u32, vk: usize, scan: isize) { let h = window(pid); unsafe { PostMessageW(h, 0x100, vk, scan << 16 | 1); std::thread::sleep(Duration::from_millis(80)); PostMessageW(h, 0x101, vk, (0xC000_0000u32 as isize) | scan << 16 | 1); } }

struct Live { paths: Paths, http: Http, ctx: JobCtx }
impl Live {
    fn make(&self, game: &str, kind: LoaderKind, name: &str) -> R<Profile> {
        let loader = if kind == LoaderKind::Vanilla { Loader::default() } else { Loader { kind, version: loaders::recommended(&loaders::versions(&self.http, kind, game, &self.ctx.cancel)?).unwrap().version.clone() } };
        profile::create(&self.paths, &profile::load_all(&self.paths).0, profile::NewProfile { name: name.into(), game_version: game.into(), snapshot: false, loader, custom_dir: None, memory_mb: 3072, jvm_args: String::new(), window: (1280, 720), fullscreen: false })
    }
    fn ready(&self, p: &mut Profile) -> R<(install::Installed, java::JavaInstall)> {
        let inst = install::install(&self.http, &self.paths, &p.game_version, &p.loader, 12, false, &self.ctx)?;
        let req = inst.version.java();
        let j = match java::pick(&p.java, &req, &java::detect(&self.paths)) { java::Pick::Ready(j, _) => j, java::Pick::Missing(_) => java::install_runtime(&self.http, &self.paths, &req.component, 12, &self.ctx)? };
        options::seed(&self.paths, p, install::jar_info(&inst.client_jar).map(|i| i.0))?;
        Ok((inst, j))
    }
    /// Start the game and hand its exit back through the returned thread.
    fn start(&self, p: &Profile, inst: &install::Installed, j: &java::JavaInstall, extra: &Extra) -> R<(u32, std::thread::JoinHandle<launch::Exit>)> {
        let spec = launch::build_spec_with(&self.paths, p, inst, &j.exe(), &Session::demo_for_smoke_test(), "", extra)?;
        launch::prepare(&self.paths, inst, &spec)?;
        let run = launch::start(&self.paths, p, &spec)?;
        let (pid, pp, g) = (run.pid, self.paths.clone(), p.game_dir(&self.paths));
        Ok((pid, std::thread::spawn(move || run.wait(&pp, &g))))
    }
    fn log(&self, p: &Profile) -> String { northstar_core::crash::read_tail(&p.game_dir(&self.paths).join("logs/latest.log"), 1 << 20).unwrap_or_default() }
    fn files(&self, p: &Profile) -> Vec<String> { let mut v: Vec<_> = std::fs::read_dir(p.game_dir(&self.paths).join("mods")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect(); v.sort(); v }
}

fn vulkan(l: &Live, game: &str) -> R<()> {
    let mut p = l.make(game, LoaderKind::Fabric, "Live Vulkan")?;
    let cat = Modrinth { http: &l.http, cancel: &l.ctx.cancel };
    let t = Target { kind: ContentKind::Mod, game: game.into(), loader: p.loader.kind };
    let reqs: Vec<Request> = ["sodium", "fabric-api"].iter().map(|s| Request { project: s.to_string(), version: None }).collect();
    let plan = modrinth::resolve(&cat, &t, &[], &reqs, &l.ctx.cancel)?;
    content::apply_plan(&l.http, &l.paths, &mut p, &plan, 4, &l.ctx)?;
    options::change(&l.paths, &mut p, &[("soundCategory_master".into(), Some("0.0".into())), ("onboardAccessibility".into(), Some("false".into()))])?;
    let before = l.files(&p);
    println!("before: {before:?}; draws with {}", renderer::describe(&l.paths, &p, &content::list(&l.paths, &p)?));
    let c = renderer::check(&cat, &l.paths, &p, gpu::probe(&std::env::current_exe().unwrap())?.support())?;
    println!("check: release {:?}, {:?}, blockers {:?}, conflicts {:?}, not verified {:?}", c.version.as_ref().map(|v| &v.version_number), c.gpu, c.blockers, c.conflicts.iter().map(|x| (&x.1, &x.2)).collect::<Vec<_>>(), c.unverified);
    renderer::enable(&l.http, &cat, &l.paths, &mut p, &c, 4, &l.ctx)?;
    println!("after: {:?}; draws with {}", l.files(&p), renderer::describe(&l.paths, &p, &content::list(&l.paths, &p)?));
    let (inst, j) = l.ready(&mut p)?;
    let (_, w) = l.start(&p, &inst, &j, &Extra::default())?;
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(50) && !w.is_finished() { std::thread::sleep(Duration::from_millis(300)); }
    let alive = !w.is_finished();
    if alive { Running::ask_to_close(&l.paths, p.id)?; }
    let e = w.join().unwrap();
    println!("alive after {}s: {alive}; exit {e:?}", t0.elapsed().as_secs());
    for x in l.log(&p).lines().filter(|x| { let x = x.to_lowercase(); x.contains("vulkan") || x.contains("error") || x.contains("exception") }).take(25) { println!("  | {x}"); }
    if e.crashed() { let d = northstar_core::crash::diagnose(&l.paths, &p, e.code, e.crash_report.as_deref()); println!("diagnosis: {} / {:?} / can undo: {}", d.title, d.renderer, d.can_undo); }
    let s = p.renderer_trial.clone().unwrap().snapshot;
    renderer::restore(&l.paths, &mut p, &s)?;
    println!("undone: same files as before = {}", l.files(&p) == before);
    Ok(())
}

fn bench_run(l: &Live, game: &str) -> R<()> {
    let mut p = l.make(game, LoaderKind::Vanilla, "Live Bench")?;
    options::change(&l.paths, &mut p, &[("soundCategory_master".into(), Some("0.0".into())), ("onboardAccessibility".into(), Some("false".into())), ("tutorialStep".into(), Some("none".into()))])?;
    let (inst, j) = l.ready(&mut p)?;
    println!("supported: {}", bench::supported(&inst.client_jar));
    // Let the game create its own demo world: Tab selects the first button of the title screen, Enter presses it.
    let (pid, w) = l.start(&p, &inst, &j, &Extra::default())?;
    let t0 = Instant::now();
    while !l.log(&p).contains("joined the game") && !w.is_finished() && t0.elapsed() < Duration::from_secs(150) {
        std::thread::sleep(Duration::from_secs(5));
        if t0.elapsed() > Duration::from_secs(12) { press(pid, 0x09, 0x0F); std::thread::sleep(Duration::from_millis(300)); press(pid, 0x0D, 0x1C); }
    }
    println!("demo world after {}s: {}", t0.elapsed().as_secs(), l.log(&p).contains("joined the game"));
    std::thread::sleep(Duration::from_secs(10));
    if !w.is_finished() { Running::ask_to_close(&l.paths, p.id)?; }
    println!("closed: {:?}; worlds {:?}", w.join().unwrap(), bench::worlds(&l.paths, &p));
    println!("options written by the game: {:?}", ["preferredGraphicsBackend", "inactivityFpsLimit", "maxFps", "enableVsync", "graphicsPreset"].map(|k| options::load(&l.paths, &p).get(k).map(str::to_owned)));
    let kept = std::fs::read(p.options_file(&l.paths)).unwrap();
    let Some(world) = bench::worlds(&l.paths, &p).first().cloned() else { return Ok(()) };
    let s = bench::Setup { world, render_distance: 8, window: (1280, 720), seconds: 30 };
    for a in [GraphicsApi::OpenGl, GraphicsApi::Vulkan] {
        renderer::set_graphics_api(&l.paths, &mut p, a)?;
        let label = renderer::describe(&l.paths, &p, &[]);
        let (prep, extra) = bench::prepare(&l.paths, &p, &s, None)?;
        let (_, w) = l.start(&p, &inst, &j, &extra)?;
        let from = bench::supervise(&l.paths, &p, &s, &l.ctx);
        let e = w.join().unwrap();
        println!("{label}: exit {e:?}");
        for x in l.log(&p).lines().filter(|x| { let x = x.to_lowercase(); x.contains("backend") || x.contains("vulkan") || x.contains("opengl") }).take(6) { println!("  | {x}"); }
        match from.and_then(|f| bench::finish(&l.paths, &p, &s, &prep, &j.exe(), f, label, 0)) { Ok(r) => println!("  {} seconds, average {:.1}, 95% of seconds at least {}, lowest {}: {:?}", r.fps.len(), r.average(), r.slow_seconds(), r.lowest(), r.fps), Err(e) => println!("  no result: {e}") }
        drop(prep);
        let snap = p.renderer_trial.clone().unwrap().snapshot;
        println!("  game kept the choice: {:?}", options::load(&l.paths, &p).get(GraphicsApi::KEY));
        renderer::restore(&l.paths, &mut p, &snap)?;
    }
    println!("options unchanged at the end: {}; worlds {:?}", std::fs::read(p.options_file(&l.paths)).unwrap() == kept, bench::worlds(&l.paths, &p));
    Ok(())
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.iter().any(|x| x == gpu::PROBE_ARG) { println!("{}", serde_json::to_string(&gpu::probe_here()).unwrap()); return; }
    let l = Live { paths: Paths::at(a[2].clone().into()).unwrap(), http: Http::new(Arc::new(RwLock::new(Default::default()))), ctx: JobCtx::default() };
    let r = if a[1] == "bench" { bench_run(&l, &a[3]) } else { vulkan(&l, &a[3]) };
    if let Err(e) = r { println!("FAILED: {e}"); std::process::exit(1); }
}
