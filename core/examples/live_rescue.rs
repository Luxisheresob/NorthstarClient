//! Developer check with the real game in demo mode: a profile that fails with a broken mod, Safe Mode, going back, and
//! whether other programs can open the running game. Not part of the app. Usage: live_rescue <data-dir> <version>
use northstar_core::jobs::JobCtx;
use northstar_core::launch::{self, Extra, Session};
use northstar_core::loaders::{self, Loader, LoaderKind};
use northstar_core::net::Http;
use northstar_core::paths::Paths;
use northstar_core::profile::{self, Profile};
use northstar_core::{content, guard, install, java, options, rescue, restore};
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

#[link(name = "kernel32")]
unsafe extern "system" { fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut std::ffi::c_void; fn CloseHandle(h: *mut std::ffi::c_void) -> i32; }
/// Whether this ordinary program could write into the game, as an injector does.
fn open(pid: u32) -> bool { /* SAFETY: plain system calls; the handle is closed again. */ unsafe { let h = OpenProcess(0x2 | 0x8 | 0x10 | 0x20, 0, pid); let ok = !h.is_null(); if ok { CloseHandle(h); } ok } }

fn jar(f: &Path, meta: &str) { let mut z = zip::ZipWriter::new(std::fs::File::create(f).unwrap()); z.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default()).unwrap(); z.write_all(meta.as_bytes()).unwrap(); z.finish().unwrap(); }

struct Live { paths: Paths, http: Http }
impl Live {
    /// Start `p`, let it run for a while, then close it. Returns whether it was still running, and how it ended.
    fn play(&self, p: &Profile, keep_out: bool, secs: u64) -> northstar_core::Result<(bool, launch::Exit)> {
        let inst = install::install(&self.http, &self.paths, &p.game_version, &p.loader, 12, false, &JobCtx::default())?;
        let j = match java::pick(&p.java, &inst.version.java(), &java::detect(&self.paths)) { java::Pick::Ready(j, _) => j, java::Pick::Missing(m) => { println!("{m} Using the newest one."); java::detect(&self.paths).into_iter().max_by_key(|j| j.major).unwrap() } };
        let spec = launch::build_spec_with(&self.paths, p, &inst, &j.exe(), &Session::demo_for_smoke_test(), "", &Extra { keep_out, ..Default::default() })?;
        launch::prepare(&self.paths, &inst, &spec)?;
        let run = launch::start(&self.paths, p, &spec)?;
        let pid = run.pid;
        assert!(run.open.is_none(), "{:?}", run.open);
        let (pp, g) = (self.paths.clone(), p.game_dir(&self.paths));
        let w = std::thread::spawn(move || run.wait(&pp, &g));
        println!("  another program can write into it: {}", open(pid));
        assert_eq!(open(pid), !keep_out);
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(secs) && !w.is_finished() { std::thread::sleep(Duration::from_millis(300)); }
        let alive = !w.is_finished();
        if alive { assert!(launch::running_pid(&self.paths, p.id) == Some(pid) && northstar_core::sys::sample_process(pid).is_some() && open(pid) != keep_out); launch::Running::kill_pid(&self.paths, p.id)?; }
        Ok((alive, w.join().unwrap()))
    }
    fn log(&self, p: &Profile) -> String { std::fs::read_to_string(p.game_dir(&self.paths).join("logs/latest.log")).unwrap_or_default() }
}

fn main() -> northstar_core::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let l = Live { paths: Paths::at(a[1].clone().into())?, http: Http::new(Arc::new(RwLock::new(Default::default()))) };
    let v = loaders::versions(&l.http, LoaderKind::Fabric, &a[2], &Default::default())?;
    let loader = Loader { kind: LoaderKind::Fabric, version: loaders::recommended(&v).unwrap().version.clone() };
    let mut p = profile::create(&l.paths, &profile::load_all(&l.paths).0, profile::NewProfile { name: "Rescue".into(), game_version: a[2].clone(), snapshot: false, loader, custom_dir: None, memory_mb: 2048, jvm_args: String::new(), window: (960, 540), fullscreen: false })?;
    let g = p.game_dir(&l.paths);
    jar(&g.join("mods/fine.jar"), r#"{"schemaVersion":1,"id":"fine","version":"1","name":"Fine"}"#);
    options::change(&l.paths, &mut p, &[("soundCategory_master".into(), Some("0.0".into())), ("onboardAccessibility".into(), Some("false".into())), ("renderDistance".into(), Some("5".into()))])?;
    let inst = install::install(&l.http, &l.paths, &p.game_version, &p.loader, 12, false, &JobCtx::default())?;
    options::seed(&l.paths, &mut p, install::jar_info(&inst.client_jar).map(|i| i.0))?;
    assert!(guard::check(&l.paths, &p).is_empty());

    println!("1. a mod that can't load");
    restore::create(&l.paths, &p, "Add Broken")?;
    jar(&g.join("mods/broken.jar"), r#"{"schemaVersion":1,"id":"broken","version":"1","name":"Broken","depends":{"not-there":"*"}}"#);
    let (alive, e) = l.play(&p, true, 20)?;
    println!("  running {alive}, {e:?}");
    // Fabric shows its own window and waits. However long that stays open, it is not a start that worked.
    assert!(e.crashed());
    let e = launch::Exit { seconds: 600, ..e };
    restore::after_exit(&l.paths, &p, &e, false)?;
    let v = rescue::view(&l.paths, &p, &content::list(&l.paths, &p)?);
    println!("  suspects: {:?}", v.mods.iter().map(|m| (&m.title, &m.why)).collect::<Vec<_>>());
    let (pt, diff) = v.undo().expect("a way back").clone();
    println!("  going back: {diff:?}");

    println!("2. Safe Mode");
    let before = std::fs::read_to_string(p.options_file(&l.paths)).unwrap();
    rescue::begin(&l.paths, &p)?;
    let (alive, e) = l.play(&rescue::safe(&p), true, 35)?;
    let log = l.log(&p);
    println!("  running {alive}, {e:?}\n  fabric in the log: {}, first lines: {:?}", log.to_lowercase().contains("fabric"), log.lines().take(3).collect::<Vec<_>>());
    assert!(alive && !log.to_lowercase().contains("fabric"));
    rescue::end(&l.paths, &p)?;
    assert_eq!(before, std::fs::read_to_string(p.options_file(&l.paths)).unwrap());
    assert!(g.join("mods/broken.jar").is_file() && g.join("mods/fine.jar").is_file());

    println!("3. after going back");
    restore::roll_back(&l.paths, &mut p, &pt.id, true)?;
    assert!(!g.join("mods/broken.jar").exists());
    let (alive, e) = l.play(&p, true, 35)?;
    println!("  running {alive}, {e:?}\n  {:?}", l.log(&p).lines().filter(|l| l.contains("Loading") || l.contains("\t- fine")).collect::<Vec<_>>());
    assert!(alive);
    println!("4. with the protection switched off");
    println!("  running {}", l.play(&p, false, 15)?.0);
    println!("ALL DONE");
    Ok(())
}
