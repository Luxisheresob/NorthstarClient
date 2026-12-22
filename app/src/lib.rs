//! NorthstarClient's interface: state, navigation and message handling. Screens live in their own modules.
pub mod access_view;
pub mod art;
pub mod backend;
mod dialogs;
mod discover;
mod downloads;
pub mod elsewhere_view;
mod library;
pub mod live;
mod performance;
mod profile_view;
pub mod rescue_view;
pub mod scene;
mod settings_view;
pub mod theme;
pub mod widgets;

use backend::{Backend, Msg, Pick};
use dialogs::Dialog;
use egui::{Align, Context, Key, Layout, Modifiers, RichText, TextureHandle, Ui};
use northstar_core::account::{Accounts, DeviceCode};
use northstar_core::content::{ContentItem, ContentKind};
use northstar_core::crash::Diagnosis;
use northstar_core::java::JavaInstall;
use northstar_core::jobs::{JobStatus, JobView};
use northstar_core::loaders::{LoaderKind, LoaderVersion};
use northstar_core::modconfig::ConfigFile;
use northstar_core::mojang::{JavaReq, Manifest};
use northstar_core::profile::{self, Profile};
use northstar_core::settings::{AfterLaunch, Contrast, Motion, Settings};
use northstar_core::spots::{self, Spot};
use northstar_core::updates::Release;
use northstar_core::{Error, launch, logging, paths, sys};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant, SystemTime};
use theme::Palette;
use uuid::Uuid;
use widgets::*;

pub enum Load<T> { Idle, Busy, Ready(T), Failed(Error) }
impl<T> Load<T> {
    pub fn ready(&self) -> Option<&T> { if let Load::Ready(v) = self { Some(v) } else { None } }
    pub fn from(r: northstar_core::Result<T>) -> Self { match r { Ok(v) => Load::Ready(v), Err(e) => Load::Failed(e) } }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Screen { Library, Profile, Discover, Downloads, Performance, Settings, Crash }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tab { Overview, Mods, Packs, Shaders, Settings, Config, Rescue, Files, Logs }

pub struct Toast { good: bool, text: String, until: Instant }
#[derive(Default)]
pub struct Monitor { pub pid: u32, pub memory: u64, pub cpu: f32, pub last: Option<(Instant, u64)>, pub history: Vec<u64>, pub since: i64 }

/// Everything known about the profile whose details are open.
#[derive(Default)]
pub struct Details {
    pub id: Option<Uuid>,
    pub updates: Option<Result<backend::Updates, Error>>,
    pub checking: bool,
    pub configs: Option<Vec<ConfigFile>>,
    pub logs: Option<Vec<(String, PathBuf, SystemTime)>>,
    pub log: Option<(PathBuf, Option<Result<String, String>>)>,
    pub shots: Option<Vec<(PathBuf, u64)>>,
    pub search: String,
    /// Ticked rows. They stay ticked while the filter changes.
    pub picked: HashSet<Uuid>,
    pub draft: Option<Profile>,
    pub text_edits: HashMap<String, String>,
    /// Show every world and server instead of the first few.
    pub all_spots: bool,
    /// Height of each content row, so that rows outside the view need no drawing.
    pub heights: HashMap<Uuid, f32>,
}

pub struct App {
    pub be: Arc<Backend>,
    rx: Receiver<Msg>,
    pub pal: Palette,
    styled: Option<(Palette, bool, u32)>,
    system: (bool, bool, Instant),
    pub settings: Settings,
    pub accounts: Accounts,
    pub profiles: Vec<Profile>,
    pub screen: Screen,
    pub tab: Tab,
    pub dialog: Option<Dialog>,
    pub manifest: Load<(Manifest, bool)>,
    pub loaders: HashMap<(LoaderKind, String), Load<Vec<LoaderVersion>>>,
    pub javas: Option<Vec<JavaInstall>>,
    pub java_reqs: HashMap<String, Load<JavaReq>>,
    pub content: HashMap<Uuid, Load<Vec<ContentItem>>>,
    /// Changes that wait for a restart, by profile.
    pub pending: HashMap<Uuid, northstar_core::pending::Queue>,
    pub rescue: HashMap<Uuid, northstar_core::rescue::View>,
    pub allowed_mods: Vec<northstar_core::guard::Allowed>,
    /// Worlds and servers, and whether the version can start right in one.
    pub spots: HashMap<Uuid, (Vec<Spot>, bool)>,
    /// Filter of the library, which appears once there are many profiles.
    pub find_profile: String,
    pub details: Details,
    pub discover: discover::Discover,
    pub settings_view: settings_view::View,
    pub performance: performance::View,
    pub access: access_view::View,
    /// What each profile draws with, worked out when its content is read.
    renderers: HashMap<Uuid, String>,
    pub usage: Option<northstar_core::cache::Usage>,
    pub backups: Option<Vec<northstar_core::backup::Found>>,
    pub running: HashMap<Uuid, Monitor>,
    last_poll: Option<Instant>,
    pub crash: Option<(Uuid, Diagnosis)>,
    /// Text of the crash page's report, prepared once.
    crash_report: Option<String>,
    pub code: Option<(DeviceCode, Instant)>,
    pub sign_in_job: Option<u64>,
    pub sign_in_error: Option<Error>,
    pub release: Option<Result<Option<Release>, Error>>,
    /// A version of the launcher that was installed while this one runs.
    pub updated: Option<String>,
    pub images: HashMap<String, Option<TextureHandle>>,
    toasts: Vec<Toast>,
    pub jobs: Vec<JobView>,
    known_jobs: HashSet<u64>,
    focus_search: bool,
}

impl App {
    pub fn new(ctx: &Context, be: Arc<Backend>, rx: Receiver<Msg>, settings: Settings, warning: Option<String>) -> Self {
        theme::fonts(ctx);
        let c = ctx.clone();
        be.jobs.set_wake(move || c.request_repaint());
        let (accounts, w2) = Accounts::load(&be.paths);
        let (profiles, bad) = profile::load_all(&be.paths);
        let mut a = App {
            be, rx, pal: theme::NIGHT, styled: None, system: (sys::high_contrast(), sys::reduced_motion(), Instant::now()), settings, accounts, profiles,
            screen: Screen::Library, tab: Tab::Overview, dialog: None, manifest: Load::Busy, loaders: HashMap::new(), javas: None, java_reqs: HashMap::new(), content: HashMap::new(), pending: HashMap::new(),
            rescue: HashMap::new(), allowed_mods: vec![], spots: HashMap::new(), find_profile: String::new(), details: Details::default(), discover: Default::default(), settings_view: Default::default(), performance: Default::default(), access: Default::default(), renderers: HashMap::new(), usage: None, backups: None, running: HashMap::new(), last_poll: None, crash: None, crash_report: None, code: None, sign_in_job: None, sign_in_error: None,
            release: None, updated: None, images: HashMap::new(), toasts: vec![], jobs: vec![], known_jobs: HashSet::new(), focus_search: false,
        };
        for w in warning.into_iter().chain(w2).chain(bad) { a.toast(false, w); }
        // Versions up to 0.2.0 could store a CurseForge key. It has no use any more.
        let _ = a.be.secrets.delete("curseforge-api-key");
        a.be.load_manifest(false);
        a.be.load_javas();
        if a.settings.privacy.update_checks && northstar_core::updates::configured(&a.be.http) { a.be.check_release(); }
        for p in a.profiles.clone() { a.refresh_content(&p); }
        a.be.reconnect(a.accounts.current().map(|x| (Some(x.uuid.clone()), a.settings.client_id(), a.play_with(false, false))));
        // The first frame already needs the text styles.
        a.restyle(ctx);
        a
    }

    // ---- helpers used by the screens ----
    pub fn toast(&mut self, good: bool, text: impl Into<String>) {
        let text = text.into();
        if !good { logging::warn(&text); }
        self.toasts.retain(|t| t.text != text);
        self.toasts.push(Toast { good, until: Instant::now() + Duration::from_secs(if good { 6 } else { 14 }), text });
    }
    pub fn report<T>(&mut self, r: northstar_core::Result<T>) -> Option<T> { match r { Ok(v) => Some(v), Err(e) => { self.toast(false, e.to_string()); None } } }
    pub fn save_settings(&mut self) {
        self.settings.sanitize();
        *self.be.privacy.write().unwrap_or_else(|e| e.into_inner()) = self.settings.privacy.clone();
        let r = paths::write_json(&self.be.paths.settings(), &self.settings);
        self.report(r);
    }
    pub fn update_job(&self) -> Option<&JobView> { self.jobs.iter().find(|j| j.kind == northstar_core::jobs::JobKind::Update && j.running()) }
    /// Nothing else is being downloaded or installed.
    pub fn can_restart(&self) -> bool { !self.be.jobs.snapshot().iter().any(|j| j.running() && j.kind != northstar_core::jobs::JobKind::Update) }
    /// Close, and open the version that was just installed.
    pub fn restart_launcher(&mut self, ctx: &Context) {
        self.save_settings();
        let r = self.be.program().ok_or_else(|| Error::invalid("NorthstarClient does not know where its own program is")).and_then(|p| northstar_core::updates::restart(&p));
        if self.report(r).is_some() { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
    }
    pub fn threads(&self) -> usize { self.settings.parallel_downloads as usize }
    pub fn selected(&self) -> Option<&Profile> { self.settings.selected_profile.and_then(|id| self.profile(id)).or(self.profiles.first()) }
    pub fn profile(&self, id: Uuid) -> Option<&Profile> { self.profiles.iter().find(|p| p.id == id) }
    pub fn select(&mut self, id: Uuid) { if self.settings.selected_profile != Some(id) { self.settings.selected_profile = Some(id); self.save_settings(); } }
    pub fn refresh_content(&mut self, p: &Profile) { self.content.entry(p.id).or_insert(Load::Busy); self.be.load_content(p.clone()); }
    pub fn items(&self, id: Uuid) -> &[ContentItem] { match self.content.get(&id) { Some(Load::Ready(v)) => v, _ => &[] } }
    pub fn mod_count(&self, id: Uuid) -> usize { self.on_count(id, ContentKind::Mod) }
    pub fn on_count(&self, id: Uuid, k: ContentKind) -> usize { self.items(id).iter().filter(|i| i.kind == k && i.enabled && i.present).count() }
    pub fn renderer_of(&self, id: Uuid) -> String { self.renderers.get(&id).cloned().unwrap_or_else(|| "Checking".into()) }
    fn note_renderer(&mut self, id: Uuid) { if let Some(p) = self.profile(id) { let d = northstar_core::renderer::describe(&self.be.paths, p, self.items(id)); self.renderers.insert(id, d); self.performance.forget(id); } }
    pub fn job_for(&self, id: Uuid) -> Option<&JobView> { self.jobs.iter().find(|j| j.profile == Some(id) && j.running()) }
    pub fn store(&mut self, p: Profile) {
        let r = profile::save(&self.be.paths, &p);
        if self.report(r).is_some() { self.upsert(p); }
    }
    fn upsert(&mut self, p: Profile) { match self.profiles.iter_mut().find(|x| x.id == p.id) { Some(x) => *x = p, None => self.profiles.insert(0, p) } }
    pub fn open_profile(&mut self, id: Uuid, tab: Tab) {
        if self.details.id != Some(id) { self.details = Details { id: Some(id), ..Default::default() }; }
        self.select(id);
        self.screen = Screen::Profile;
        self.tab = tab;
        if let Some(p) = self.profile(id).cloned() {
            self.refresh_content(&p);
            self.need_java_req(&p.game_version);
            if tab == Tab::Mods && self.details.updates.is_none() && self.settings.privacy.auto_mod_updates && self.settings.privacy.modrinth { self.details.checking = true; self.be.load_updates(p); }
        }
    }
    pub fn need_java_req(&mut self, game: &str) { if !self.java_reqs.contains_key(game) { self.java_reqs.insert(game.into(), Load::Busy); self.be.load_java_req(game.into()); } }
    pub fn need_loaders(&mut self, k: LoaderKind, game: &str) {
        if k == LoaderKind::Vanilla || game.is_empty() { return; }
        let key = (k, game.to_owned());
        if let std::collections::hash_map::Entry::Vacant(e) = self.loaders.entry(key) { e.insert(Load::Busy); self.be.load_loaders(k, game.into()); }
    }
    pub fn launch(&mut self, id: Uuid) { self.start(id, false, false) }
    pub(crate) fn start(&mut self, id: Uuid, safe: bool, backup: bool) { self.start_in(id, safe, backup, None) }
    /// Start a profile, and go straight to a world or server if one is given.
    pub(crate) fn start_in(&mut self, id: Uuid, safe: bool, backup: bool, place: Option<launch::Place>) {
        let Some(p) = self.profile(id).cloned() else { return };
        if self.job_for(id).is_some() || self.running.contains_key(&id) { return; }
        match self.accounts.current() {
            None => self.dialog = Some(Dialog::SignInFirst(id)),
            Some(a) => { let u = a.uuid.clone(); self.be.launch_at(p, (Some(u), self.settings.client_id(), self.play_with(safe, backup)), place); }
        }
    }
    pub fn start_sign_in(&mut self) {
        self.code = None;
        self.sign_in_error = None;
        match northstar_core::account::check_client_id(&self.settings.client_id()) { Ok(id) => self.sign_in_job = Some(self.be.sign_in(id)), Err(e) => self.sign_in_error = Some(e) }
    }
    pub fn image(&mut self, key: &str) -> Option<TextureHandle> {
        if let Some(i) = self.images.get(key) { return i.clone(); }
        if key.starts_with("https://") && !(self.settings.privacy.images && self.settings.privacy.modrinth) { return None; }
        if self.images.len() > 400 { self.images.clear(); }
        self.images.insert(key.into(), None);
        self.be.load_image(key.into());
        None
    }
    /// The picture of a world or server.
    pub fn spot_image(&mut self, i: &spots::Icon) -> Option<TextureHandle> {
        match i {
            spots::Icon::None => None,
            spots::Icon::File(f) => self.image(&f.to_string_lossy()),
            spots::Icon::Png(b) => {
                let key = format!("server:{:x}", { use std::hash::{DefaultHasher, Hash, Hasher}; let mut h = DefaultHasher::new(); b.hash(&mut h); h.finish() });
                if let Some(i) = self.images.get(&key) { return i.clone(); }
                self.images.insert(key.clone(), None);
                self.be.load_png(key, b.clone());
                None
            }
        }
    }
    pub fn wants_focus(&mut self) -> bool { std::mem::take(&mut self.focus_search) }

    // ---- messages ----
    fn pump(&mut self, ctx: &Context) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Manifest(r) => self.manifest = Load::from(r),
                Msg::LoaderVersions(k, g, r) => { self.loaders.insert((k, g), Load::from(r)); }
                Msg::Javas(v) => self.javas = Some(v),
                Msg::JavaReq(g, r) => { self.java_reqs.insert(g, Load::from(r)); }
                Msg::Search(..) | Msg::Project(..) | Msg::Curated(..) => self.discover.receive(m),
                Msg::BatchOver(k) => self.discover.batch_over(&k),
                Msg::Usage(u) => self.usage = Some(u),
                Msg::Backups(v) => self.backups = Some(v),
                Msg::Vulkan(id, r) => if self.selected().is_some_and(|p| p.id == id) { self.performance.vulkan = Load::from(r); },
                Msg::Benchmarks(id, v, ok) => self.performance.runs = Some((id, v, ok)),
                Msg::Plan(seq, r) => if let Some(Dialog::Plan(d)) = &mut self.dialog { if d.seq == seq { d.plan = Load::from(r); } },
                Msg::Content(id, r) => { self.content.insert(id, Load::from(r)); self.note_renderer(id); }
                Msg::Spots(id, v, ok) => { self.spots.insert(id, (v, ok)); }
                Msg::Pending(id, q) => { self.pending.insert(id, q); }
                Msg::Applied(id, o) => self.applied(id, o),
                Msg::Updates(id, r) => if self.details.id == Some(id) { self.details.checking = false; self.details.updates = Some(r); },
                Msg::Configs(id, v) => if self.details.id == Some(id) { self.details.configs = Some(v); self.details.text_edits.clear(); },
                Msg::Logs(id, v) => if self.details.id == Some(id) { self.details.logs = Some(v); },
                Msg::LogText(f, r) => if let Some(l) = &mut self.details.log { if l.0 == f { l.1 = Some(r); } },
                Msg::Shots(id, v) => if self.details.id == Some(id) { self.details.shots = Some(v); },
                Msg::Code(d) => { let until = Instant::now() + Duration::from_secs(d.expires_in); self.code = Some((d, until)); }
                Msg::Account(a) => {
                    let fresh = !self.accounts.list.iter().any(|x| x.uuid == a.uuid);
                    let keep = self.accounts.selected.clone().filter(|_| !fresh && self.sign_in_job.is_none());
                    self.accounts.upsert(a.clone());
                    if keep.is_some() { self.accounts.selected = keep; }
                    if self.sign_in_job.take().is_some() { self.toast(true, format!("Signed in as {}", a.name)); if matches!(self.dialog, Some(Dialog::SignInFirst(_))) { self.dialog = None; } }
                    self.code = None;
                    let r = self.accounts.save(&self.be.paths);
                    self.report(r);
                }
                Msg::AccountFailed(e) => { self.code = None; self.sign_in_job = None; if e != Error::Cancelled { self.sign_in_error = Some(e); } }
                Msg::NeedJava(id, req, m, play) => self.dialog = Some(Dialog::NeedJava { id, req, message: m, play }),
                Msg::Rescue(id, v, a) => { self.rescue.insert(id, *v); self.allowed_mods = a; }
                Msg::Cheats(id, v) => self.dialog = Some(Dialog::Cheats { id, found: v }),
                Msg::Checked(f, r) => self.checked(f, r),
                Msg::Started(id) => { self.running.insert(id, Monitor { since: paths::now_unix(), ..Default::default() }); self.last_poll = None; if self.settings.after_launch == AfterLaunch::Minimize { ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)); } }
                Msg::Exited(id, exit, d) => {
                    self.running.remove(&id);
                    let name = self.profile(id).map(|p| p.name.clone()).unwrap_or_default();
                    if let Some(p) = self.profile(id).cloned() { self.refresh_content(&p); if self.details.id == Some(id) { (self.details.configs, self.details.logs, self.details.shots) = (None, None, None); } }
                    match d {
                        Some(d) => { self.crash = Some((id, d)); self.crash_report = None; self.screen = Screen::Crash; self.dialog = None; ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false)); ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational)); }
                        None => self.toast(true, format!("{name} closed after {}", span(exit.seconds))),
                    }
                }
                Msg::Profile(p, open) => { let id = p.id; self.upsert((*p).clone()); self.refresh_content(&p); if self.details.id == Some(id) { self.details.draft = None; } if open { self.open_profile(id, Tab::Overview); } }
                Msg::ProfilesChanged => { self.profiles = profile::load_all(&self.be.paths).0; if self.screen == Screen::Profile && self.details.id.is_some_and(|i| self.profile(i).is_none()) { self.screen = Screen::Library; } }
                Msg::Local(r) => match r { Ok(l) => self.dialog = Some(Dialog::Local(Box::new(l))), Err(e) => self.dialog = Some(Dialog::Refused(e)) },
                Msg::Pack(r) => match r { Ok(v) => { self.be.check_pack(v.clone()); self.dialog = Some(Dialog::Import(Box::new(rescue_view::ImportDraft::new(v)))) } Err(e) => self.dialog = Some(Dialog::Refused(e)) },
                Msg::Elsewhere(picked, r) => self.elsewhere(picked, r),
                Msg::Brought(name, notes) => self.brought(name, notes),
                Msg::Picked(w, f) => self.picked(w, f),
                Msg::Image(k, i) => { let t = i.map(|i| ctx.load_texture(&k, i, Default::default())); self.images.insert(k, t); }
                Msg::Access(r, saved) => self.access.receive(r, saved),
                Msg::Release(r) => self.release = Some(r),
                Msg::Updated(v) => {
                    (self.release, self.updated) = (None, Some(v));
                    // Straight away if that interrupts nothing. Otherwise a card offers it.
                    if self.can_restart() && self.running.is_empty() && self.dialog.is_none() && matches!(self.screen, Screen::Library | Screen::Settings | Screen::Downloads) { self.restart_launcher(ctx); }
                }
                Msg::Toast(g, t) => if !t.is_empty() { self.toast(g, t) },
            }
        }
    }
    fn picked(&mut self, w: Pick, f: PathBuf) {
        match w {
            Pick::Content(k) => if let Some(p) = self.details.id.and_then(|i| self.profile(i)).cloned() { self.be.inspect_local(p, f, k) },
            Pick::Backup => self.offer_restore(f),
            Pick::PresentMon(id, run) => if let Some(p) = self.profile(id).cloned() { self.be.import_frames(p, run, f); },
            Pick::SaveReport => if let Some(t) = &self.crash_report { let r = paths::atomic_write(&f, t.as_bytes()); if self.report(r).is_some() { self.toast(true, "The crash summary was saved. It was not sent anywhere."); } },
            Pick::Modpack => self.be.inspect_pack(f),
            Pick::Instance => self.be.look_elsewhere(f),
            Pick::JavaFolder(id) => match northstar_core::java::inspect_selected(&f) {
                Ok(j) => {
                    if let Some(d) = self.details.draft.as_mut().filter(|d| d.id == id) { d.java = northstar_core::java::JavaChoice::Custom(j.home.clone()); }
                    else if let Some(mut p) = self.profile(id).cloned() { p.java = northstar_core::java::JavaChoice::Custom(j.home.clone()); self.store(p); }
                    self.toast(true, format!("Java {} selected", j.version));
                }
                Err(e) => self.toast(false, e.to_string()),
            },
            Pick::GameFolder => if let Some(Dialog::New(n)) = &mut self.dialog { n.dir = Some(f); },
            Pick::ExportTo(id) => if let (Some(p), Some(Dialog::Export { opts, .. })) = (self.profile(id).cloned(), &self.dialog) { let o = *opts; self.be.export(p, f, o); self.dialog = None; },
        }
    }

    fn poll_games(&mut self, ctx: &Context) {
        if self.last_poll.is_some_and(|t| t.elapsed() < Duration::from_millis(1500)) { if !self.running.is_empty() { ctx.request_repaint_after(Duration::from_millis(1500)); } return; }
        self.last_poll = Some(Instant::now());
        let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f32;
        for p in self.profiles.clone() {
            match launch::running_pid(&self.be.paths, p.id).and_then(|pid| Some((pid, sys::sample_process(pid)?))) {
                Some((pid, s)) => {
                    let m = self.running.entry(p.id).or_insert_with(|| Monitor { since: p.last_played.unwrap_or_else(paths::now_unix), ..Default::default() });
                    if let Some((t, c)) = m.last { m.cpu = ((s.cpu_100ns.saturating_sub(c)) as f32 / 1e7 / t.elapsed().as_secs_f32().max(0.1) / cores * 100.0).min(100.0); }
                    m.last = Some((Instant::now(), s.cpu_100ns));
                    (m.pid, m.memory) = (pid, s.memory_mb);
                    m.history.push(s.memory_mb);
                    if m.history.len() > 120 { m.history.remove(0); }
                }
                // Games started by this window are removed by their exit message instead.
                None => if self.running.get(&p.id).is_some_and(|m| paths::now_unix() - m.since > 10) { self.running.remove(&p.id); },
            }
        }
    }

    fn restyle(&mut self, ctx: &Context) {
        if self.system.2.elapsed() > Duration::from_secs(5) { self.system = (sys::high_contrast(), sys::reduced_motion(), Instant::now()); }
        let hc = match self.settings.contrast { Contrast::System => self.system.0, Contrast::Standard => false, Contrast::High => true };
        let rm = match self.settings.motion { Motion::System => self.system.1, Motion::Full => false, Motion::Reduced => true };
        let want = (if hc { theme::CONTRAST } else { theme::NIGHT }, rm, (self.settings.text_scale * 100.0) as u32);
        if self.styled != Some(want) { self.pal = want.0; theme::apply(ctx, &want.0, rm, self.settings.text_scale); self.styled = Some(want); }
    }

    fn shortcuts(&mut self, ctx: &Context) {
        if self.dialog.is_some() || self.settings_view.capturing.is_some() { return; }
        let hit = |m, k| ctx.input_mut(|i| i.consume_key(m, k));
        for (k, s) in [(Key::Num1, Screen::Library), (Key::Num2, Screen::Discover), (Key::Num3, Screen::Downloads), (Key::Num4, Screen::Performance), (Key::Num5, Screen::Settings)] { if hit(Modifiers::CTRL, k) { self.go(s); } }
        if hit(Modifiers::CTRL, Key::N) { self.new_profile(); }
        if hit(Modifiers::CTRL, Key::F) { self.focus_search = true; }
        if hit(Modifiers::NONE, Key::F5) { if let Some(p) = self.selected().cloned() { self.refresh_content(&p); } if matches!(self.manifest, Load::Failed(_)) { self.manifest = Load::Busy; self.be.load_manifest(true); } (self.details.configs, self.details.logs, self.details.shots) = (None, None, None); }
        if hit(Modifiers::ALT, Key::ArrowLeft) && matches!(self.screen, Screen::Profile | Screen::Crash) { self.screen = Screen::Library; }
        let dropped = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect::<Vec<_>>());
        for f in dropped.into_iter().take(1) {
            let ext = f.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
            let Some(p) = self.selected().cloned().filter(|_| ext != "mrpack") else { if ext == "mrpack" { self.be.inspect_pack(f); } else { self.toast(false, "Create a profile first, then drop the file again"); } continue };
            match ext.as_str() { "jar" => { self.open_profile(p.id, Tab::Mods); self.be.inspect_local(p, f, ContentKind::Mod) } "zip" => { let shader = self.screen == Screen::Profile && self.tab == Tab::Shaders; self.open_profile(p.id, if shader { Tab::Shaders } else { Tab::Packs }); self.be.inspect_local(p, f, if shader { ContentKind::Shader } else { ContentKind::ResourcePack }) } _ => self.toast(false, "Drop a .jar mod, a .zip resource pack or a .mrpack file") }
        }
    }
    pub fn go(&mut self, s: Screen) { if s == Screen::Discover { self.discover.ensure(); } if s == Screen::Settings { self.usage = None; self.backups = None; } self.screen = s; }
    /// Show what a backup contains before anything is unpacked.
    pub fn offer_restore(&mut self, f: PathBuf) { match northstar_core::backup::inspect(&f) { Ok(i) => self.dialog = Some(Dialog::Restore { file: f, info: i }), Err(e) => self.dialog = Some(Dialog::Refused(e)) } }

    fn rail(&mut self, ui: &mut Ui) {
        let p = self.pal;
        let wide = ui.available_width() > 120.0;
        rail_sky(ui.painter(), ui.max_rect().expand2(egui::vec2(12.0, 0.0)), &p);
        ui.add_space(14.0);
        if wide { wordmark(ui, &p); } else { let (r, _) = ui.allocate_exact_size(egui::vec2(48.0, 40.0), egui::Sense::hover()); star(ui.painter(), r.center(), 14.0, p.star); }
        ui.add_space(18.0);
        let active = self.jobs.iter().filter(|j| j.running()).count();
        for (i, label, s) in [(Icon::Library, "Library", Screen::Library), (Icon::Compass, "Discover", Screen::Discover), (Icon::Download, "Downloads", Screen::Downloads), (Icon::Gauge, "Performance", Screen::Performance), (Icon::Gear, "Settings", Screen::Settings)] {
            let on = self.screen == s || s == Screen::Library && matches!(self.screen, Screen::Profile | Screen::Crash);
            let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 42.0), egui::Sense::click());
            let name = if s == Screen::Downloads && active > 0 { format!("{label}, {active} active") } else { label.to_owned() };
            resp.widget_info(|| egui::WidgetInfo::selected(egui::accesskit::Role::Tab, true, on, &name));
            let pt = ui.painter();
            if on {
                if p.high_contrast { pt.rect_filled(r, 8, p.raised); } else { let (warm, cool) = (p.panel.lerp_to_gamma(p.star, 0.24), p.panel.lerp_to_gamma(p.raised, 0.3)); pt.add(shade_shape(r, 9, [warm, cool, cool, warm])); }
                pt.rect_filled(egui::Rect::from_min_size(r.min + egui::vec2(0.0, 9.0), egui::vec2(3.0, 24.0)), 2, p.star);
            } else if resp.hovered() { pt.rect_filled(r, 8, p.panel.gamma_multiply(0.7)); }
            if resp.has_focus() { pt.rect_stroke(r, 8, egui::Stroke::new(2.0, p.star), egui::StrokeKind::Inside); }
            let col = if on { p.text } else { p.muted };
            icon(pt, egui::Rect::from_center_size(egui::pos2(if wide { r.left() + 24.0 } else { r.center().x }, r.center().y), egui::Vec2::splat(19.0)), i, if on { p.star } else { p.muted });
            if wide { pt.text(egui::pos2(r.left() + 46.0, r.center().y), egui::Align2::LEFT_CENTER, label, if on { theme::strong(15.0) } else { egui::FontId::proportional(15.0) }, col); }
            if s == Screen::Downloads && active > 0 { let c = egui::pos2(r.right() - 18.0, r.center().y); pt.circle_filled(c, 10.0, p.star); pt.text(c, egui::Align2::CENTER_CENTER, active.to_string(), theme::strong(13.0), p.on_star); }
            if !wide { resp.clone().on_hover_text(label); }
            if resp.clicked() { self.go(s); }
        }
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.add_space(12.0);
            let name = self.accounts.current().map(|a| a.name.clone());
            let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 50.0), egui::Sense::click());
            let text = name.as_deref().unwrap_or("Not signed in");
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, format!("Account: {text}")));
            let pt = ui.painter().with_clip_rect(r);
            if resp.hovered() { pt.rect_filled(r, 8, p.panel); }
            if resp.has_focus() { pt.rect_stroke(r, 8, egui::Stroke::new(2.0, p.star), egui::StrokeKind::Inside); }
            // A small sky of the player's own, with the first letter of the name.
            let face = egui::Rect::from_center_size(egui::pos2(if wide { r.left() + 24.0 } else { r.center().x }, r.center().y), egui::Vec2::splat(32.0));
            match &name {
                Some(n) => {
                    if p.high_contrast { pt.rect_stroke(face, 8, egui::Stroke::new(1.0, p.line), egui::StrokeKind::Inside); } else { scene::show(ui, face, 8, scene::seed(n), scene::Kind::Sky); }
                    pt.text(face.center(), egui::Align2::CENTER_CENTER, n.chars().next().unwrap_or('?').to_uppercase(), theme::strong(16.0), p.text);
                    pt.circle(face.right_bottom() - egui::vec2(3.0, 3.0), 4.5, p.good, egui::Stroke::new(2.0, p.rail));
                }
                None => icon(&pt, face.shrink(5.0), Icon::Person, p.muted),
            }
            if wide {
                pt.text(r.min + egui::vec2(50.0, 8.0), egui::Align2::LEFT_TOP, text, egui::FontId::proportional(15.0), p.text);
                pt.text(r.min + egui::vec2(50.0, 28.0), egui::Align2::LEFT_TOP, if name.is_some() { "Signed in" } else { "Sign in to play" }, egui::FontId::proportional(13.0), p.muted);
            }
            if resp.on_hover_text("Manage accounts").clicked() { self.settings_view.category = settings_view::Category::Accounts; self.settings_view.search.clear(); self.go(Screen::Settings); }
        });
    }

    fn activity(&mut self, ui: &mut Ui) {
        let p = self.pal;
        let Some(j) = self.jobs.iter().find(|j| j.running()).cloned() else { return };
        ui.horizontal(|ui| {
            ui.label(RichText::new(&j.title).font(theme::strong(14.0)));
            ui.label(muted(&p, if j.cancelling { "Cancelling".into() } else { j.stage.clone() }));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Show").on_hover_text("Open Downloads").clicked() { self.screen = Screen::Downloads; }
                let more = self.jobs.iter().filter(|j| j.running()).count() - 1;
                if more > 0 { ui.label(muted(&p, format!("{more} more"))); }
                downloads::progress(ui, &p, &j, 180.0);
            });
        });
    }

    fn show_toasts(&mut self, ctx: &Context) {
        self.toasts.retain(|t| t.until > Instant::now());
        let p = self.pal;
        let mut close = None;
        // Dialogs have their buttons at the bottom, which a notification must not cover.
        let (at, off) = if self.dialog.is_some() { (egui::Align2::RIGHT_TOP, [-20.0, 16.0]) } else { (egui::Align2::RIGHT_BOTTOM, [-20.0, -64.0]) };
        egui::Area::new(egui::Id::unique("notifications")).anchor(at, off).order(egui::Order::Tooltip).show(ctx, |ui| {
            for (i, t) in self.toasts.iter().enumerate() {
                egui::Frame::new().fill(p.raised).stroke(egui::Stroke::new(1.0, if t.good { p.ice } else { p.bad })).corner_radius(8).inner_margin(egui::Margin::symmetric(14, 10)).show(ui, |ui| {
                    ui.set_width(340.0);
                    ui.horizontal_top(|ui| {
                        let (r, _) = ui.allocate_exact_size(egui::Vec2::splat(20.0), egui::Sense::hover());
                        icon(ui.painter(), r, if t.good { Icon::Check } else { Icon::Warning }, if t.good { p.good } else { p.bad });
                        ui.allocate_ui(egui::vec2(268.0, 0.0), |ui| { ui.set_min_width(268.0); ui.add(egui::Label::new(&t.text).wrap()) });
                        if icon_button(ui, &p, Icon::Close, "Dismiss notification").clicked() { close = Some(i); }
                    });
                });
            }
        });
        if let Some(i) = close { self.toasts.remove(i); }
        if !self.toasts.is_empty() { ctx.request_repaint_after(Duration::from_millis(500)); }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.restyle(ctx);
        self.pump(ctx);
        self.jobs = self.be.jobs.snapshot();
        for j in self.jobs.clone() {
            if j.running() { self.known_jobs.insert(j.id); } else if self.known_jobs.remove(&j.id) {
                // Failures that have their own dialog or page are not repeated as a notification.
                if let JobStatus::Failed(e) = &j.status { if !matches!(self.dialog, Some(Dialog::NeedJava { .. } | Dialog::Cheats { .. })) && j.kind != northstar_core::jobs::JobKind::Account { self.toast(false, format!("{}: {e}", j.title)); } }
            }
        }
        self.poll_games(ctx);
        self.shortcuts(ctx);
        if self.jobs.iter().any(|j| j.running()) { ctx.request_repaint_after(Duration::from_millis(120)); }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let p = self.pal;
        let wide = ui.available_width() > 920.0;
        egui::Panel::left("navigation").resizable(false).show_separator_line(p.high_contrast).exact_size(if wide { 196.0 } else { 72.0 }).frame(egui::Frame::new().fill(p.rail).inner_margin(egui::Margin::symmetric(12, 0))).show(ui, |ui| self.rail(ui));
        if self.settings.show_activity && self.screen != Screen::Downloads && self.jobs.iter().any(|j| j.running()) {
            egui::Panel::bottom("activity").resizable(false).show_separator_line(false).frame(egui::Frame::new().fill(p.panel).inner_margin(egui::Margin::symmetric(20, 8))).show(ui, |ui| self.activity(ui));
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(p.sky).inner_margin(egui::Margin { left: 26, right: 14, top: 22, bottom: 0 })).show(ui, |ui| {
            night_sky(ui.painter(), ui.max_rect().expand2(egui::vec2(26.0, 22.0)), &p, matches!(self.screen, Screen::Library | Screen::Downloads));
            // On very wide windows the content stays centred at a readable width.
            let all = ui.available_rect_before_wrap();
            let r = egui::Rect::from_center_size(all.center(), egui::vec2(all.width().min(1240.0), all.height()));
            ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| match self.screen {
                Screen::Library => self.library(ui),
                Screen::Profile => self.profile_view(ui),
                Screen::Discover => self.discover_view(ui),
                Screen::Downloads => self.downloads_view(ui),
                Screen::Performance => self.performance_view(ui),
                Screen::Settings => self.settings_page(ui),
                Screen::Crash => self.crash_view(ui),
            });
        });
        let ctx = ui.ctx().clone();
        self.dialogs(&ctx);
        self.show_toasts(&ctx);
    }
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] { self.pal.sky.to_normalized_gamma_f32() }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) { self.be.jobs.cancel_all(); }
}

/// Scrollable page body that leaves room for the scroll bar.
pub fn page<R>(ui: &mut Ui, id: &str, f: impl FnOnce(&mut Ui) -> R) -> R {
    egui::ScrollArea::vertical().id_salt(id).auto_shrink(false).show(ui, |ui| {
        egui::Frame::new().inner_margin(egui::Margin { left: 2, right: 16, top: 2, bottom: 28 }).show(ui, |ui| { ui.set_width(ui.available_width()); f(ui) }).inner
    }).inner
}
