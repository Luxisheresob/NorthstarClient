//! Connects the screens to the core. Everything slow runs on a background thread and answers with a `Msg`.
use egui::ColorImage;
use northstar_core::account::{self, Account, DeviceCode};
use northstar_core::backup::{self, Found};
use northstar_core::bench;
use northstar_core::cache::{self, Usage};
use northstar_core::content::{self, ContentItem, ContentKind, LocalFile, Provider};
use northstar_core::crash::{self, Diagnosis};
use northstar_core::curated::{self, Listing};
use northstar_core::gpu::{self, Support};
use northstar_core::renderer::{self, Check, GraphicsApi};
use northstar_core::java::{self, JavaInstall};
use northstar_core::jobs::{Cancel, JobCtx, JobKind, Jobs};
use northstar_core::launch::{self, Exit, Running, Session};
use northstar_core::loaders::{self, Loader, LoaderKind, LoaderVersion};
use northstar_core::modconfig::{self, ConfigFile};
use northstar_core::modrinth::{self, Catalogue, Choice, Modrinth, Plan, Project, Query, Request, SearchPage, Target, Version};
use northstar_core::mojang::{JavaReq, Manifest};
use northstar_core::net::{Http, Service};
use crate::rescue_view::Play;
use northstar_core::guard::{self, Finding};
use northstar_core::pack::{self, Checked, ExportOptions, ImportOptions, Preview};
use northstar_core::paths::Paths;
use northstar_core::profile::{self, Profile};
use northstar_core::settings::Privacy;
use northstar_core::sys::SecretStore;
use northstar_core::updates::{self, Release};
use northstar_core::{Error, Result, companion, install, ipc, options, pending, rescue, restore};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime};
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pick { Content(ContentKind), Modpack, Backup, JavaFolder(Uuid), GameFolder, ExportTo(Uuid), PresentMon(Uuid, Uuid), SaveReport, /// A folder of another launcher.
    Instance }

/// Updates found for a profile, and files their provider has removed.
#[derive(Default)]
pub struct Updates { pub new: HashMap<Uuid, Version>, pub gone: HashSet<Uuid> }
/// The curated list together with what Modrinth says about its projects.
pub struct Curated { pub list: Listing, pub projects: HashMap<String, Project>, /// Why project details are missing.
    pub note: Option<String> }

pub enum Msg {
    Manifest(Result<(Manifest, bool)>),
    LoaderVersions(LoaderKind, String, Result<Vec<LoaderVersion>>),
    Javas(Vec<JavaInstall>),
    JavaReq(String, Result<JavaReq>),
    Search(u64, Result<SearchPage>),
    Project(String, Result<(Project, Vec<Version>)>),
    Plan(u64, Result<Plan>),
    Content(Uuid, Result<Vec<ContentItem>>),
    Updates(Uuid, Result<Updates>),
    Curated(String, Result<Curated>),
    /// Keys of a batch that was installed or cancelled.
    BatchOver(Vec<String>),
    Usage(Usage),
    Vulkan(Uuid, Result<Check>),
    Backups(Vec<Found>),
    Benchmarks(Uuid, Vec<bench::Run>, bool),
    Configs(Uuid, Vec<ConfigFile>),
    Logs(Uuid, Vec<(String, PathBuf, SystemTime)>),
    LogText(PathBuf, std::result::Result<String, String>),
    Shots(Uuid, Vec<(PathBuf, u64)>),
    Code(DeviceCode),
    Account(Account),
    AccountFailed(Error),
    NeedJava(Uuid, JavaReq, String, Play),
    /// Restore points, suspects and the state after the last start.
    Rescue(Uuid, Box<rescue::View>, Vec<guard::Allowed>),
    /// Files that keep the profile from starting.
    Cheats(Uuid, Vec<Finding>),
    /// What can be had from a pack.
    Checked(PathBuf, Result<Vec<Checked>>),
    Started(Uuid),
    Exited(Uuid, Exit, Option<Diagnosis>),
    /// What waits for the next restart of a profile.
    Pending(Uuid, pending::Queue),
    /// The waiting changes were applied, or undone.
    Applied(Uuid, pending::Outcome),
    Profile(Box<Profile>, bool),
    ProfilesChanged,
    Local(Result<LocalFile>),
    Pack(Result<Preview>),
    /// Instances of other launchers, and whether the player picked their folder.
    Elsewhere(bool, Result<Vec<northstar_core::migrate::Found>>),
    /// What changed on the way from another launcher.
    Brought(String, Vec<String>),
    Picked(Pick, PathBuf),
    Image(String, Option<ColorImage>),
    Release(Result<Option<Release>>),
    /// This version of the launcher was installed and is used from the next start on.
    Updated(String),
    Toast(bool, String),
    /// Worlds and servers of a profile, and whether its version can start right in one.
    Spots(Uuid, Vec<northstar_core::spots::Spot>, bool),
    /// Answer of the access service, and what is stored on this computer afterwards.
    Access(Result<crate::access_view::Step>, Option<northstar_core::access::Confirmed>),
}

pub struct Backend {
    pub paths: Paths,
    pub http: Http,
    pub privacy: Arc<RwLock<Privacy>>,
    pub jobs: Jobs,
    pub secrets: Arc<dyn SecretStore>,
    tx: Mutex<Sender<Msg>>,
    sessions: Mutex<HashMap<String, (Session, Instant)>>,
    /// Profiles the player force-closed; their exit is not a crash.
    killed: Mutex<HashSet<Uuid>>,
    /// Program that answers `--probe-graphics`; the launcher itself, except in tests.
    prober: Mutex<Option<PathBuf>>,
    gpu: Mutex<Option<Support>>,
    /// Where other launchers keep their data, if not in the usual place. Only tests set it.
    pub appdata: Mutex<Option<PathBuf>>,
    /// Open channels to in-game screens, by profile.
    pub(crate) lines: Mutex<HashMap<Uuid, ipc::Line>>,
    /// Where the players of running games are, as their in-game mods say.
    pub(crate) places: Mutex<HashMap<Uuid, launch::Place>>,
    /// Games that start again as soon as they have closed.
    pub(crate) again: Mutex<HashMap<Uuid, crate::live::Again>>,
}

impl Backend {
    pub fn new(paths: Paths, http: Http, privacy: Arc<RwLock<Privacy>>, secrets: Arc<dyn SecretStore>) -> (Arc<Self>, Receiver<Msg>) {
        let (tx, rx) = channel();
        (Arc::new(Backend { paths, http, privacy, jobs: Jobs::default(), secrets, tx: Mutex::new(tx), sessions: Mutex::default(), killed: Mutex::default(), prober: Mutex::default(), gpu: Mutex::default(), appdata: Mutex::default(), lines: Mutex::default(), places: Mutex::default(), again: Mutex::default() }), rx)
    }
    pub fn set_prober(&self, exe: PathBuf) { *self.prober.lock().unwrap_or_else(|e| e.into_inner()) = Some(exe); }
    pub fn program(&self) -> Option<PathBuf> { self.prober.lock().unwrap_or_else(|e| e.into_inner()).clone() }
    pub fn send(&self, m: Msg) {
        let _ = self.tx.lock().unwrap_or_else(|e| e.into_inner()).send(m);
        self.jobs.wake();
    }
    /// Small background request without an entry in Downloads.
    fn bg(self: &Arc<Self>, f: impl FnOnce(&Arc<Backend>) -> Msg + Send + 'static) {
        let b = self.clone();
        std::thread::spawn(move || { let m = f(&b); b.send(m) });
    }

    /// The profile as it is on disk right now.
    pub(crate) fn fresh(&self, id: Uuid) -> Result<Profile> { profile::load_all(&self.paths).0.into_iter().find(|x| x.id == id).ok_or_else(|| Error::invalid("The profile no longer exists")) }

    // ---- lookups ----
    pub fn load_manifest(self: &Arc<Self>, force: bool) { self.bg(move |b| Msg::Manifest(install::manifest(&b.http, &b.paths, force, &Cancel::default()))) }
    pub fn load_loaders(self: &Arc<Self>, k: LoaderKind, game: String) { self.bg(move |b| { let r = loaders::versions(&b.http, k, &game, &Cancel::default()); Msg::LoaderVersions(k, game, r) }) }
    pub fn load_javas(self: &Arc<Self>) { self.bg(|b| Msg::Javas(java::detect(&b.paths))) }
    pub fn load_java_req(self: &Arc<Self>, game: String) { self.bg(move |b| { let r = install::resolve(&b.http, &b.paths, &game, &Loader::default(), &Cancel::default()).map(|v| v.java()); Msg::JavaReq(game, r) }) }
    pub fn search(self: &Arc<Self>, seq: u64, q: Query) { self.bg(move |b| { let c = Cancel::default(); Msg::Search(seq, Modrinth { http: &b.http, cancel: &c }.search(&q)) }) }
    pub fn load_project(self: &Arc<Self>, id: String, t: Target) {
        self.bg(move |b| {
            let c = Cancel::default();
            let r = { let m = Modrinth { http: &b.http, cancel: &c }; m.project(&id).and_then(|p| Ok((m.versions(&id, &t)?, p))) }.map(|(mut v, p)| { v.retain(|v| t.fits(v)); (p, v) });
            Msg::Project(id, r)
        })
    }
    pub fn load_curated(self: &Arc<Self>, game: String, force: bool) {
        self.bg(move |b| {
            let ctx = JobCtx::default();
            let r = curated::load_with_projects(&b.http, &b.paths, &game, force, &ctx).map(|(list, projects, note)| Curated { list, projects, note });
            Msg::Curated(game, r)
        })
    }
    pub fn load_usage(self: &Arc<Self>) { self.bg(|b| Msg::Usage(cache::usage(&b.paths, &b.http))) }
    pub fn clear_cache(self: &Arc<Self>) { self.bg(|b| { let r = cache::clear(&b.paths, &b.http); b.send(match r { Ok(()) => Msg::Toast(true, "The cache was cleared".into()), Err(e) => Msg::Toast(false, e.to_string()) }); Msg::Usage(cache::usage(&b.paths, &b.http)) }) }
    fn support(&self) -> Support {
        if let Some(s) = self.gpu.lock().unwrap_or_else(|e| e.into_inner()).clone() { return s; }
        let exe = self.program();
        let s = match exe.ok_or_else(|| Error::invalid("The graphics check is not available here")).and_then(|e| gpu::probe(&e)) { Ok(p) => p.support(), Err(e) => return Support::Unknown(e.to_string()) };
        *self.gpu.lock().unwrap_or_else(|e| e.into_inner()) = Some(s.clone());
        s
    }
    pub fn check_vulkan(self: &Arc<Self>, p: Profile) { self.bg(move |b| { let c = Cancel::default(); Msg::Vulkan(p.id, renderer::check(&Modrinth { http: &b.http, cancel: &c }, &b.paths, &p, b.support())) }) }
    pub fn load_backups(self: &Arc<Self>) { self.bg(|b| Msg::Backups(backup::list(&b.paths))) }
    pub fn load_benchmarks(self: &Arc<Self>, p: Profile) { self.bg(move |b| { let jar = b.paths.versions().join(&p.game_version).join(format!("{}.jar", p.game_version)); Msg::Benchmarks(p.id, bench::runs(&b.paths, &p), !jar.is_file() || bench::supported(&jar)) }) }
    pub fn import_frames(self: &Arc<Self>, p: Profile, run: Uuid, f: PathBuf) {
        self.bg(move |b| {
            let r = std::fs::metadata(&f).map_err(|e| Error::io("Could not open the file", e)).and_then(|m| if m.len() > 256 << 20 { Err(Error::invalid("The recording is too large")) } else { std::fs::read(&f).map_err(|e| Error::io("Could not open the file", e)) })
                .and_then(|t| bench::parse_presentmon(&String::from_utf8_lossy(&t))).and_then(|x| bench::attach_frames(&b.paths, &p, run, x));
            if let Err(e) = r { b.send(Msg::Toast(false, e.to_string())); }
            b.load_benchmarks(p);
            Msg::Toast(true, String::new())
        })
    }
    /// `choices` is a batch of ticked results; `reqs` are then the optional extras.
    pub fn plan(self: &Arc<Self>, seq: u64, p: Profile, kind: ContentKind, choices: Vec<Choice>, reqs: Vec<Request>) {
        self.bg(move |b| {
            let c = Cancel::default();
            let t = Target { kind, game: p.game_version.clone(), loader: p.loader.kind };
            let m = Modrinth { http: &b.http, cancel: &c };
            Msg::Plan(seq, pending::after(&b.paths, &p).and_then(|l| if choices.is_empty() { modrinth::resolve(&m, &t, &l, &reqs, &c) } else { modrinth::resolve_many(&m, &t, &l, &choices, &reqs, &c) }))
        })
    }
    pub fn load_content(self: &Arc<Self>, p: Profile) { let b = self.clone(); std::thread::spawn(move || b.tell(&p)); }
    pub fn load_updates(self: &Arc<Self>, p: Profile) {
        self.bg(move |b| {
            let r = content::list(&b.paths, &p).and_then(|l| {
                let c = Cancel::default();
                let mut out = Updates::default();
                for kind in ContentKind::IN_PROFILE {
                    let mine: Vec<_> = l.iter().filter(|i| i.kind == kind && i.present && i.source.provider() == Some(Provider::Modrinth) && i.sha512.len() == 128).collect();
                    let t = Target { kind, game: p.game_version.clone(), loader: p.loader.kind };
                    let found = Modrinth { http: &b.http, cancel: &c }.updates(&mine.iter().map(|i| i.sha512.clone()).collect::<Vec<_>>(), &t)?;
                    for i in mine {
                        if found.gone.contains(&i.sha512) { out.gone.insert(i.id); }
                        if let Some(v) = found.new.get(&i.sha512) { if v.files.iter().all(|f| f.hashes.sha512 != i.sha512) { out.new.insert(i.id, v.clone()); } }
                    }
                }
                Ok(out)
            });
            Msg::Updates(p.id, r)
        })
    }
    pub fn load_configs(self: &Arc<Self>, p: Profile) { self.bg(move |b| Msg::Configs(p.id, modconfig::scan(&b.paths, &p, &content::list(&b.paths, &p).unwrap_or_default()))) }
    pub fn load_logs(self: &Arc<Self>, p: Profile) { self.bg(move |b| Msg::Logs(p.id, crash::logs(&b.paths, &p))) }
    pub fn load_log_text(self: &Arc<Self>, f: PathBuf) { self.bg(move |_| { let r = crash::read_tail(&f, 400 * 1024).map_err(|e| e.to_string()); Msg::LogText(f, r) }) }
    pub fn load_shots(self: &Arc<Self>, p: Profile) {
        self.bg(move |b| {
            let mut v: Vec<_> = std::fs::read_dir(p.game_dir(&b.paths).join("screenshots")).into_iter().flatten().flatten().filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("png"))).map(|e| (e.path(), e.metadata().map(|m| m.len()).unwrap_or(0))).collect();
            v.sort();
            v.reverse();
            v.truncate(60);
            Msg::Shots(p.id, v)
        })
    }
    /// Project image from Modrinth, or a local screenshot preview. Decoding is limited in size.
    pub fn load_image(self: &Arc<Self>, key: String) {
        self.bg(move |b| {
            let bytes = if key.starts_with("https://") { b.picture(&key) } else { std::fs::metadata(&key).ok().filter(|m| m.len() < 64 << 20).and_then(|_| std::fs::read(&key).ok()) };
            let img = bytes.and_then(|x| decode(&x, if key.starts_with("https://") { 96 } else { 320 }));
            Msg::Image(key, img)
        })
    }
    /// The picture of a server, which comes with the server list.
    pub fn load_png(self: &Arc<Self>, key: String, png: Vec<u8>) { self.bg(move |_| { let i = decode(&png, 64); Msg::Image(key, i) }) }
    pub fn check_release(self: &Arc<Self>) { self.bg(|b| Msg::Release(updates::check(&b.http, &JobCtx::default()))) }
    pub fn inspect_local(self: &Arc<Self>, p: Profile, f: PathBuf, kind: ContentKind) { self.bg(move |b| Msg::Local(content::inspect_local(&b.paths, &p, &f, kind))) }
    pub fn inspect_pack(self: &Arc<Self>, f: PathBuf) { self.bg(move |_| Msg::Pack(pack::inspect(&f))) }

    /// Native file dialog on its own thread, so the window keeps painting.
    pub fn pick(self: &Arc<Self>, what: Pick, name: String) {
        let b = self.clone();
        std::thread::spawn(move || {
            let d = rfd::FileDialog::new();
            let r = match what {
                Pick::Content(ContentKind::Mod) => d.set_title("Choose a mod").add_filter("Mods", &["jar"]).pick_file(),
                Pick::Content(ContentKind::Shader) => d.set_title("Choose a shader pack").add_filter("Shader packs", &["zip"]).pick_file(),
                Pick::Content(_) => d.set_title("Choose a resource pack").add_filter("Resource packs", &["zip"]).pick_file(),
                Pick::Backup => d.set_title("Choose a NorthstarClient backup").add_filter("NorthstarClient backups", &["zip"]).set_directory(backup::folder(&b.paths)).pick_file(),
                Pick::PresentMon(..) => d.set_title("Choose a PresentMon recording").add_filter("PresentMon recordings", &["csv"]).pick_file(),
                Pick::SaveReport => d.set_title("Save the crash summary").set_file_name("northstar-crash.txt").add_filter("Text", &["txt"]).save_file(),
                Pick::Modpack => d.set_title("Choose a Modrinth pack").add_filter("Modrinth packs", &["mrpack"]).pick_file(),
                Pick::Instance => d.set_title("Choose the folder of an instance").pick_folder(),
                Pick::JavaFolder(_) => d.set_title("Choose a Java folder").pick_folder(),
                Pick::GameFolder => d.set_title("Choose an empty folder").pick_folder(),
                Pick::ExportTo(_) => d.set_title("Export profile").set_file_name(format!("{}.mrpack", name.replace(|c: char| !c.is_alphanumeric() && c != ' ' && c != '-', "_"))).add_filter("Modrinth pack", &["mrpack"]).save_file(),
            };
            if let Some(f) = r { b.send(Msg::Picked(what, f)); }
        });
    }

    // ---- jobs ----
    /// `batch`: keys of the ticked results this plan came from.
    pub fn install_plan(self: &Arc<Self>, p: Profile, plan: Plan, batch: Vec<String>, threads: usize) {
        let b = self.clone();
        let title = match plan.install.as_slice() { [] => format!("Update {}", p.name), [i] => format!("{} for {}", i.project.title, p.name), v => format!("{} and {} more for {}", v[0].project.title, v.len() - 1, p.name) };
        self.jobs.spawn(JobKind::Content, Some(p.id), title, true, move |ctx| {
            let mut p = b.fresh(p.id)?;
            // While the game runs its files stay as they are: the new ones wait for the restart.
            let wait = launch::running_pid(&b.paths, p.id).is_some();
            if !wait { restore::create(&b.paths, &p, &match plan.install.as_slice() { [i] => format!("{} {}", if i.replaces.is_some() { "Update" } else { "Install" }, i.project.title), v => format!("Install or update {} items", v.len()) })?; }
            let r = if wait { pending::queue_install(&b.http, &b.paths, &p, &plan, threads, ctx) } else { content::apply_plan(&b.http, &b.paths, &mut p, &plan, threads, ctx) };
            // After a failure the selection stays, so that it can be changed and tried again.
            if matches!(r, Ok(()) | Err(Error::Cancelled)) { b.send(Msg::BatchOver(batch.clone())); }
            r?;
            if wait { b.send(Msg::Toast(true, format!("Downloaded for {}. Pending restart.", p.name))); b.settle(p.id); return Ok(()); }
            b.send(Msg::Profile(Box::new(p.clone()), false));
            b.send(Msg::Content(p.id, content::list(&b.paths, &p)));
            Ok(())
        });
    }
    pub fn remove_items(self: &Arc<Self>, p: Profile, ids: Vec<Uuid>) {
        let b = self.clone();
        self.jobs.spawn(JobKind::Content, Some(p.id), format!("Remove {} item{} from {}", ids.len(), if ids.len() == 1 { "" } else { "s" }, p.name), false, move |ctx| {
            let mut p = b.fresh(p.id)?;
            restore::create(&b.paths, &p, &format!("Remove {} item{}", ids.len(), if ids.len() == 1 { "" } else { "s" }))?;
            let r = content::remove_many(&b.paths, &mut p, &ids, ctx);
            b.send(Msg::Content(p.id, content::list(&b.paths, &p)));
            b.send(Msg::Profile(Box::new(p.clone()), false));
            let left = r?;
            if !left.is_empty() { return Err(Error::Invalid(format!("{} could not be removed: {}", left.len(), left.iter().map(|(n, e)| format!("{n} ({e})")).collect::<Vec<_>>().join(", ")))); }
            b.send(Msg::Toast(true, format!("{} removed. The files are in the recycle bin.", ids.len())));
            Ok(())
        });
    }
    /// Fetch a modpack and show what it contains. Nothing is installed before the player agrees.
    pub fn fetch_pack(self: &Arc<Self>, title: String, v: Version) {
        let b = self.clone();
        self.jobs.spawn(JobKind::Content, None, format!("Modpack {title}"), true, move |ctx| {
            let f = modrinth::main_file(Provider::Modrinth, &v, ContentKind::Modpack)?;
            let st = b.paths.new_staging()?;
            ctx.stage("Downloading", f.size, 0);
            let dest = b.paths.cache().join("packs").join(&f.filename);
            b.http.download(Service::Modrinth, &f.url, &dest, &st.dir, &northstar_core::net::Expect { size: Some(f.size), sha512: Some(f.hashes.sha512.clone()), ..Default::default() }, ctx)?;
            b.send(Msg::Pack(pack::inspect(&dest)));
            Ok(())
        });
    }
    /// Switch a profile, or a fresh copy of it, to VulkanMod.
    pub fn enable_vulkan(self: &Arc<Self>, p: Profile, check: Check, copy: bool, threads: usize) {
        let b = self.clone();
        self.jobs.spawn(JobKind::Content, Some(p.id), format!("VulkanMod for {}", p.name), true, move |ctx| {
            let mut p = b.fresh(p.id)?;
            let mut check = check.clone();
            if copy {
                ctx.stage("Copying the profile", 0, 0);
                let name: String = p.name.chars().take(50).collect();
                p = profile::duplicate(&b.paths, &profile::load_all(&b.paths).0, &p, &format!("{} (Vulkan)", name.trim()), false)?;
                check = renderer::check(&Modrinth { http: &b.http, cancel: &ctx.cancel }, &b.paths, &p, check.gpu.clone())?;
            }
            restore::create(&b.paths, &p, "Switch to VulkanMod")?;
            let r = renderer::enable(&b.http, &Modrinth { http: &b.http, cancel: &ctx.cancel }, &b.paths, &mut p, &check, threads, ctx);
            b.send(Msg::Content(p.id, content::list(&b.paths, &p)));
            b.send(Msg::Profile(Box::new(p.clone()), false));
            r?;
            b.send(Msg::Toast(true, format!("{} now uses VulkanMod. If it does not start, you can go back with one click.", p.name)));
            Ok(())
        });
    }
    pub fn undo_renderer(self: &Arc<Self>, p: Profile) {
        let b = self.clone();
        self.jobs.spawn(JobKind::Content, Some(p.id), format!("Previous renderer for {}", p.name), true, move |ctx| {
            ctx.stage("Putting the mod list back", 0, 0);
            let mut p = b.fresh(p.id)?;
            let t = p.renderer_trial.clone().ok_or_else(|| Error::invalid("There is nothing to undo"))?;
            renderer::restore(&b.paths, &mut p, &t.snapshot)?;
            b.send(Msg::Content(p.id, content::list(&b.paths, &p)));
            b.send(Msg::Profile(Box::new(p.clone()), false));
            b.send(Msg::Toast(true, format!("{} is back to the renderer and mods from before the change", p.name)));
            Ok(())
        });
    }
    pub fn set_graphics_api(self: &Arc<Self>, p: Profile, a: GraphicsApi) {
        self.bg(move |b| match b.fresh(p.id).and_then(|mut p| renderer::set_graphics_api(&b.paths, &mut p, a).map(|_| p)) { Ok(p) => Msg::Profile(Box::new(p), false), Err(e) => Msg::Toast(false, e.to_string()) })
    }
    /// `delete`: move the profile to the recycle bin once the backup is complete.
    pub fn backup(self: &Arc<Self>, p: Profile, worlds: bool, delete: bool) {
        let b = self.clone();
        self.jobs.spawn(JobKind::Profile, Some(p.id), format!("Back up {}", p.name), true, move |ctx| {
            backup::create(&b.paths, &p, worlds, ctx)?;
            b.load_backups();
            b.send(Msg::Toast(true, format!("The backup of {} is complete", p.name)));
            if delete { b.delete(p.clone()); }
            Ok(())
        });
    }
    pub fn restore(self: &Arc<Self>, f: PathBuf) {
        let b = self.clone();
        self.jobs.spawn(JobKind::Profile, None, "Restore a backup", true, move |ctx| {
            let p = backup::restore(&b.paths, &profile::load_all(&b.paths).0, &f, ctx)?;
            b.send(Msg::Toast(true, format!("Restored as {}", p.name)));
            b.send(Msg::Profile(Box::new(p), true));
            Ok(())
        });
    }
    pub fn delete_backup(self: &Arc<Self>, f: Found) { self.bg(move |b| { if let Err(e) = trash_file(&f.file) { b.send(Msg::Toast(false, e)); } Msg::Backups(backup::list(&b.paths)) }) }
    pub fn install_local(self: &Arc<Self>, p: Profile, l: LocalFile) {
        let b = self.clone();
        self.jobs.spawn(JobKind::Content, Some(p.id), format!("{} for {}", l.title, p.name), true, move |ctx| {
            ctx.stage("Installing", 0, 0);
            restore::create(&b.paths, &p, &format!("Add {}", l.title))?;
            content::install_local(&b.paths, &p, &l)?;
            b.tell(&p);
            Ok(())
        });
    }
    pub fn install_java(self: &Arc<Self>, component: String, major: u32, threads: usize, then: Option<(Profile, Option<String>, String, Play)>) {
        let b = self.clone();
        self.jobs.spawn(JobKind::Java, None, format!("Java {major} for NorthstarClient"), true, move |ctx| {
            java::install_runtime(&b.http, &b.paths, &component, threads, ctx)?;
            b.send(Msg::Javas(java::detect(&b.paths)));
            if let Some((p, acc, id, play)) = then.clone() { b.launch(p, acc, id, play); }
            Ok(())
        });
    }
    pub fn import_pack(self: &Arc<Self>, v: Preview, o: ImportOptions, threads: usize) {
        let b = self.clone();
        self.jobs.spawn(JobKind::Profile, None, format!("Import {}", northstar_core::archive::clean(&v.index.name)), true, move |ctx| {
            let p = pack::import(&b.http, &b.paths, &profile::load_all(&b.paths).0, &v, &o, threads, ctx)?;
            b.send(Msg::Toast(true, format!("{} was imported", p.name)));
            b.send(Msg::Profile(Box::new(p), true));
            Ok(())
        });
    }
    pub fn export(self: &Arc<Self>, p: Profile, dest: PathBuf, o: ExportOptions) {
        let b = self.clone();
        self.jobs.spawn(JobKind::Profile, Some(p.id), format!("Export {}", p.name), true, move |ctx| {
            pack::export(&b.paths, &p, &dest, o, ctx)?;
            b.send(Msg::Toast(true, format!("Saved to {}", dest.display())));
            Ok(())
        });
    }
    pub fn duplicate(self: &Arc<Self>, p: Profile, name: String, worlds: bool) {
        let b = self.clone();
        self.jobs.spawn(JobKind::Profile, Some(p.id), format!("Duplicate {}", p.name), true, move |ctx| {
            ctx.stage("Copying files", 0, 0);
            let n = profile::duplicate(&b.paths, &profile::load_all(&b.paths).0, &p, &name, worlds)?;
            b.send(Msg::Profile(Box::new(n), true));
            Ok(())
        });
    }
    pub fn delete(self: &Arc<Self>, p: Profile) {
        let b = self.clone();
        self.jobs.spawn(JobKind::Profile, None, format!("Delete {}", p.name), false, move |ctx| {
            ctx.stage("Moving to the recycle bin", 0, 0);
            let m = match profile::delete(&b.paths, &p)? { profile::Removed::RecycleBin => format!("{} is in the recycle bin", p.name), profile::Removed::Kept(d) => format!("The recycle bin was not available. {} was moved to {}", p.name, d.display()) };
            b.send(Msg::Toast(true, m));
            b.send(Msg::ProfilesChanged);
            Ok(())
        });
    }
    /// Download or verify game files without starting the game.
    pub fn prepare(self: &Arc<Self>, p: Profile, threads: usize, repair: bool) {
        let b = self.clone();
        self.jobs.spawn(JobKind::Install, Some(p.id), format!("{} {}", if repair { "Repair" } else { "Get game files for" }, p.name), true, move |ctx| {
            install::install(&b.http, &b.paths, &p.game_version, &p.loader, threads, repair, ctx)?;
            b.send(Msg::Toast(true, format!("The game files for {} are complete", p.name)));
            Ok(())
        });
    }
    pub fn download_release(self: &Arc<Self>, r: Release) {
        let b = self.clone();
        self.jobs.spawn(JobKind::Update, None, format!("NorthstarClient {}", r.version), true, move |ctx| {
            let f = updates::download(&b.http, &b.paths, &r, ctx)?;
            let exe = b.program().ok_or_else(|| Error::invalid("NorthstarClient does not know where its own program is"))?;
            updates::install(&b.paths, &f, &r, &exe, ctx)?;
            b.send(Msg::Updated(r.version.clone()));
            Ok(())
        });
    }

    // ---- accounts ----
    pub fn sign_in(self: &Arc<Self>, client_id: String) -> u64 {
        let b = self.clone();
        self.jobs.spawn(JobKind::Account, None, "Microsoft sign-in", false, move |ctx| {
            let r = (|| {
                ctx.stage("Asking Microsoft for a code", 0, 0);
                let d = account::begin(&b.http, &client_id)?;
                b.send(Msg::Code(d.clone()));
                account::complete(&b.http, &*b.secrets, &client_id, &d, ctx)
            })();
            match r {
                Ok((a, s, exp)) => { b.remember(&a, s, exp); b.send(Msg::Account(a)); Ok(()) }
                Err(e) => { b.send(Msg::AccountFailed(e.clone())); Err(e) }
            }
        })
    }
    fn remember(&self, a: &Account, s: Session, expires: u64) {
        let until = Instant::now() + Duration::from_secs(expires.saturating_sub(300).min(86_400));
        self.sessions.lock().unwrap_or_else(|e| e.into_inner()).insert(a.uuid.clone(), (s, until));
    }
    pub fn forget(&self, uuid: &str) -> Result<()> {
        self.sessions.lock().unwrap_or_else(|e| e.into_inner()).remove(uuid);
        self.secrets.delete(uuid)
    }
    fn session(&self, uuid: &str, client_id: &str, ctx: &JobCtx) -> Result<Session> {
        if let Some((s, until)) = self.sessions.lock().unwrap_or_else(|e| e.into_inner()).get(uuid) { if *until > Instant::now() { return Ok(s.clone()); } }
        let (a, s, exp) = account::refresh(&self.http, &*self.secrets, client_id, uuid, ctx)?;
        self.remember(&a, s.clone(), exp);
        self.send(Msg::Account(a));
        Ok(s)
    }

    // ---- launching ----
    /// Session, game files and Java for a profile as it is on disk now.
    fn ready(&self, id: Uuid, account: Option<String>, client_id: &str, play: Play, ctx: &JobCtx) -> Result<(Profile, install::Installed, JavaInstall, Session)> {
        let uuid = account.ok_or_else(|| Error::Setup("Sign in with a Microsoft account that owns Minecraft to play.".into()))?;
        if launch::running_pid(&self.paths, id).is_some() { return Err(Error::invalid("This profile is already running")); }
        let session = self.session(&uuid, client_id, ctx)?;
        // Pick up edits made while this job was waiting or before a retry.
        let p = self.fresh(id)?;
        self.tidy_up(&p)?;
        let p = if play.safe { rescue::safe(&self.fresh(id)?) } else { self.fresh(id)? };
        let inst = install::install(&self.http, &self.paths, &p.game_version, &p.loader, play.threads, false, ctx)?;
        let req = inst.version.java();
        ctx.stage("Finding Java", 0, 0);
        let home = match java::pick(&p.java, &req, &java::detect(&self.paths)) {
            java::Pick::Ready(j, note) => { if let Some(n) = note { self.send(Msg::Toast(true, n)); } j }
            java::Pick::Missing(m) => { self.send(Msg::NeedJava(p.id, req, m.clone(), play)); return Err(Error::Setup(m)); }
        };
        Ok((p, inst, home, session))
    }
    /// Play a copy of a world for a fixed time, then store how many frames per second Minecraft reported.
    pub fn benchmark(self: &Arc<Self>, p: Profile, setup: bench::Setup, account: Option<String>, client_id: String, play: Play) {
        let b = self.clone();
        self.jobs.spawn(JobKind::Launch, Some(p.id), format!("Benchmark {}", p.name), true, move |ctx| {
            let (mut p, inst, home, session) = b.ready(p.id, account.clone(), &client_id, play, ctx)?;
            b.apply_waiting(&pending::hold(), &mut p)?;
            b.no_cheats(&p)?;
            if !bench::supported(&inst.client_jar) { return Err(Error::invalid(format!("Minecraft {} does not report its frame rate, so it can't be measured here", p.game_version))); }
            ctx.stage("Copying the world", 0, 0);
            let items = content::list(&b.paths, &p)?;
            let label = renderer::describe(&b.paths, &p, &items);
            let mods = items.iter().filter(|i| i.kind == ContentKind::Mod && i.enabled && i.present).count();
            let (prep, mut extra) = bench::prepare(&b.paths, &p, &setup, install::jar_info(&inst.client_jar).map(|i| i.0))?;
            extra.keep_out = play.keep_out;
            let spec = launch::build_spec_with(&b.paths, &p, &inst, &home.exe(), &session, &client_id, &extra)?;
            launch::prepare(&b.paths, &inst, &spec)?;
            ctx.check()?;
            let run = launch::start(&b.paths, &p, &spec)?;
            b.send(Msg::Started(p.id));
            let (paths, dir) = (b.paths.clone(), p.game_dir(&b.paths));
            let waiter = std::thread::spawn(move || run.wait(&paths, &dir));
            let from = bench::supervise(&b.paths, &p, &setup, ctx);
            let exit = waiter.join().map_err(|_| Error::invalid("The game could not be watched"))?;
            b.send(Msg::Exited(p.id, exit, None));
            ctx.stage("Reading the result", 0, 0);
            bench::finish(&b.paths, &p, &setup, &prep, &home.exe(), from?, label, mods)?;
            b.load_benchmarks(p);
            b.send(Msg::Toast(true, "The benchmark is finished. The result is on the Performance page.".into()));
            Ok(())
        });
    }
    pub fn launch(self: &Arc<Self>, p: Profile, account: Option<String>, client_id: String, play: Play) { self.launch_at(p, (account, client_id, play), None) }
    /// Start a game, and go straight to a world or server.
    pub(crate) fn launch_at(self: &Arc<Self>, p: Profile, (account, client_id, play): crate::live::Start, place: Option<launch::Place>) {
        let b = self.clone();
        self.jobs.spawn(JobKind::Launch, Some(p.id), format!("Launch {}{}", p.name, if play.safe { " in Safe Mode" } else { "" }), true, move |ctx| {
            let (mut p, inst, home, session) = b.ready(p.id, account.clone(), &client_id, play, ctx)?;
            if play.backup { backup::create(&b.paths, &b.fresh(p.id)?, true, ctx)?; b.load_backups(); }
            if !play.safe { ctx.stage("Applying pending changes", 0, 0); }
            // Held until the game runs, so that nothing changes its files in between.
            let held = pending::hold();
            if play.safe { ctx.check()?; rescue::begin(&b.paths, &p)?; } else {
                b.apply_waiting(&held, &mut p)?;
                ctx.stage("Looking for cheat clients", 0, 0);
                b.no_cheats(&p)?;
                options::seed(&b.paths, &mut p, install::jar_info(&inst.client_jar).map(|i| i.0))?;
            }
            ctx.stage("Starting Minecraft", 0, 0);
            let (mut extra, mut line) = (launch::Extra { keep_out: play.keep_out, enter: place.clone(), ..Default::default() }, None);
            let badge = northstar_core::badges::shown(&b.http);
            if companion::wanted(&p, badge) {
                extra.jvm = companion::install(&b.paths, &p.game_version)?;
                // Without the line the screen still opens and says that nothing can be changed.
                let a = ipc::Address::new();
                match b.open_line(&p, &a, play.threads) { Ok(l) => line = Some((a, l)), Err(e) => b.send(Msg::Toast(false, e.to_string())) }
            }
            let mut spec = launch::build_spec_with(&b.paths, &p, &inst, &home.exe(), &session, &client_id, &extra)?;
            if companion::wanted(&p, badge) { spec.env = companion::env(&p, badge); }
            if let Some((a, _)) = &line { spec.env.extend(a.env()); }
            launch::prepare(&b.paths, &inst, &spec)?;
            ctx.check()?;
            let run = launch::start(&b.paths, &p, &spec)?;
            if let Some(e) = &run.open { b.send(Msg::Toast(false, format!("Minecraft runs, but other programs can still change it. {e}"))); }
            if let Some((a, l)) = line { l.allow(run.pid); let _ = a.keep(&b.paths, p.id); b.lines().insert(p.id, l); }
            drop(held);
            // Read again: in Safe Mode, `p` is not what is stored.
            let mut q = b.fresh(p.id)?;
            q.last_played = Some(run.started);
            p.last_played = q.last_played;
            profile::save(&b.paths, &q)?;
            b.send(Msg::Profile(Box::new(q), false));
            b.send(Msg::Started(p.id));
            if let Some(a) = &place { b.arrived(p.id, a); }
            let shown = northstar_core::discord::show(&b.http, run.pid, northstar_core::discord::activity(&p.game_version, p.loader.kind, run.started));
            let b2 = b.clone();
            let start = (account.clone(), client_id.clone(), Play { safe: false, backup: false, ..play });
            std::thread::spawn(move || {
                let exit = run.wait(&b2.paths, &p.game_dir(&b2.paths));
                drop(shown);
                let forced = b2.killed.lock().unwrap_or_else(|e| e.into_inner()).remove(&p.id);
                let mut d = (exit.crashed() && !forced).then(|| crash::diagnose(&b2.paths, &p, exit.code, exit.crash_report.as_deref()));
                // Safe Mode says nothing about the mods, so it proves neither that they work nor that they don't.
                if play.safe { if let Some(d) = &mut d { d.can_undo = false; d.summary = format!("This happened in Safe Mode, without any mods, so your mods are probably not the cause. {}", d.summary); d.steps.insert(0, "Repair the game files in the profile's Settings tab.".into()); } }
                else if let Err(e) = restore::after_exit(&b2.paths, &p, &exit, forced) { b2.send(Msg::Toast(false, e.to_string())); }
                if let Ok(mut q) = b2.fresh(p.id) {
                    q.play_seconds += exit.seconds;
                    if !play.safe { renderer::after_exit(&mut q, &exit); }
                    if profile::save(&b2.paths, &q).is_ok() { b2.send(Msg::Profile(Box::new(q), false)); }
                }
                let fine = d.is_none() && !forced;
                b2.send(Msg::Exited(p.id, exit, d));
                b2.hang_up(p.id);
                if let Some(place) = b2.take_restart(p.id, fine) { b2.launch_at(p, start, place); }
            });
            Ok(())
        });
    }
    /// Refuse to start a profile that contains a cheat client, and show the player which file it is.
    fn no_cheats(&self, p: &Profile) -> Result<()> {
        let v = guard::check(&self.paths, p);
        let Some(f) = v.first() else { return Ok(()) };
        let e = Error::Blocked(format!("{}{} must be switched off first", f.file_name(), if v.len() > 1 { format!(" and {} more", v.len() - 1) } else { String::new() }));
        self.send(Msg::Cheats(p.id, v));
        Err(e)
    }
    pub fn force_close(self: &Arc<Self>, id: Uuid) {
        self.killed.lock().unwrap_or_else(|e| e.into_inner()).insert(id);
        self.bg(move |b| match Running::kill_pid(&b.paths, id) { Ok(()) => Msg::Toast(true, "Minecraft was closed".into()), Err(e) => { b.killed.lock().unwrap_or_else(|e| e.into_inner()).remove(&id); Msg::Toast(false, e.to_string()) } });
    }
}

pub(crate) fn decode(bytes: &[u8], max: u32) -> Option<ColorImage> {
    let mut r = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut l = image::Limits::default();
    l.max_image_width = Some(8192);
    l.max_image_height = Some(8192);
    l.max_alloc = Some(256 << 20);
    r.limits(l);
    let i = r.decode().ok()?.thumbnail(max, max).to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i))
}

/// Move a file to the recycle bin.
fn trash_file(p: &Path) -> std::result::Result<(), String> { northstar_core::sys::recycle(p).map_err(|e| e.to_string()) }

/// Open a folder in Explorer. The path is always one that NorthstarClient built itself.
pub fn open_folder(p: &Path) {
    let _ = std::fs::create_dir_all(p);
    let _ = std::process::Command::new(northstar_core::sys::windows_tool("explorer.exe")).arg(p).spawn();
}
/// Show a file in Explorer without opening it.
pub fn reveal(p: &Path) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new(northstar_core::sys::windows_tool("explorer.exe")).raw_arg(format!("/select,\"{}\"", p.display())).spawn();
}
/// Text files are opened with Notepad, never with whatever program is registered for their extension.
pub fn open_text(p: &Path) { let _ = std::process::Command::new(northstar_core::sys::windows_tool("notepad.exe")).arg(p).spawn(); }
