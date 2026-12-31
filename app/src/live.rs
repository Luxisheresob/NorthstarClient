//! Changes that wait for a restart, and the private line to the in-game mod screen.
use crate::backend::{Backend, Msg, decode};
use crate::widgets::*;
use crate::{App, theme};
use egui::{RichText, Ui};
use northstar_core::companion::{self, Desk, Host};
use northstar_core::content::{self, ContentKind};
use northstar_core::ipc::{Address, Line};
use northstar_core::jobs::{Cancel, JobKind, Jobs};
use northstar_core::net::Service;
use northstar_core::pending::{self, Held, Outcome, Queue};
use northstar_core::profile::{self, Profile};
use northstar_core::{Result, cache, guard, launch, rescue, restore, spots};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use uuid::Uuid;

/// Account, client ID and options of a start, to start again in the same way.
pub(crate) type Start = (Option<String>, String, crate::rescue_view::Play);
/// A restart that the player asked for.
pub(crate) struct Again { at: Instant, place: Option<launch::Place> }
/// A game that takes longer to close was probably not closed for the restart any more.
const CLOSES_WITHIN: Duration = Duration::from_secs(180);
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }

struct Lobby(Arc<Backend>);
impl Host for Lobby {
    fn jobs(&self) -> &Jobs { &self.0.jobs }
    fn icon(&self, url: &str) -> Option<(u32, u32, Vec<u8>)> {
        let i = decode(&self.0.picture(url)?, 64)?;
        Some((i.resolution()[0] as u32, i.resolution()[1] as u32, i.pixels().iter().flat_map(|p| p.to_srgba_unmultiplied()).collect()))
    }
    fn changed(&self, id: Uuid) { self.0.settle(id); }
    fn look(&self, p: &Profile) { self.0.send(Msg::Profile(Box::new(p.clone()), false)); }
    fn place(&self, id: Uuid, at: Option<launch::Place>) {
        // The game repeats this now and then, but only an arrival counts.
        if let Some(a) = at.as_ref().filter(|a| lock(&self.0.places).get(&id) != Some(a)) { self.0.arrived(id, a); }
        self.0.set_place(id, at);
    }
    fn restart(&self, id: Uuid) -> Result<()> { self.0.plan_restart(id) }
}

impl Backend {
    /// A picture from the cache or from Modrinth, if the player allows those.
    pub(crate) fn picture(&self, url: &str) -> Option<Vec<u8>> {
        cache::image(&self.paths, url).or_else(|| { let x = self.http.get_bytes(Service::ModrinthImages, url, 4 << 20, &Cancel::default()).ok()?; cache::keep_image(&self.paths, url, &x); Some(x) })
    }
    /// Apply what waits, while nothing else can start or change the profile.
    pub(crate) fn apply_waiting(&self, held: &Held, p: &mut Profile) -> Result<()> {
        if let Some(o) = pending::apply_held(held, &self.paths, p)? { self.send(Msg::Applied(p.id, o)); }
        Ok(())
    }
    /// Show the current state of the queue, and apply it when the game is closed.
    pub(crate) fn settle(&self, id: Uuid) {
        let Ok(mut p) = self.fresh(id) else { return };
        {
            // A game may have started while this waited for its turn.
            let held = pending::hold();
            if launch::running_pid(&self.paths, id).is_none() { if let Err(e) = self.apply_waiting(&held, &mut p) { self.send(Msg::Toast(false, e.to_string())); } }
        }
        self.tell(&p);
    }
    /// Send the queue and the content list of a profile to the window.
    pub(crate) fn tell(&self, p: &Profile) {
        match pending::load(&self.paths, p) { Ok(q) => self.send(Msg::Pending(p.id, q)), Err(e) => self.send(Msg::Toast(false, e.to_string())) }
        let items = content::list(&self.paths, p);
        let v = items.as_ref().map(|i| rescue::view(&self.paths, p, i)).unwrap_or_default();
        self.send(Msg::Content(p.id, items));
        self.send(Msg::Spots(p.id, spots::list(&self.paths, p), spots::supported(&self.paths, p)));
        self.send(Msg::Rescue(p.id, Box::new(v), guard::allowed(&self.paths)));
    }
    /// Queue a removal while the game runs.
    pub fn queue_removal(self: &Arc<Self>, p: Profile, ids: Vec<Uuid>) {
        let b = self.clone();
        self.jobs.spawn(JobKind::Content, Some(p.id), format!("Queue {} removal{} for {}", ids.len(), if ids.len() == 1 { "" } else { "s" }, p.name), false, move |ctx| {
            ctx.stage("Adding to pending changes", 0, 0);
            let r = pending::plan_removal(&b.paths, &p, &ids)?;
            pending::queue_removal(&b.paths, &p, &r.items)?;
            b.settle(p.id);
            Ok(())
        });
    }
    pub fn change_queue(self: &Arc<Self>, p: Profile, what: Change) {
        let b = self.clone();
        std::thread::spawn(move || {
            let r = match what { Change::Cancel(id) => pending::cancel(&b.paths, &p, &[id]).map(drop), Change::CancelAll => pending::cancel_all(&b.paths, &p), Change::Retry => pending::retry(&b.paths, &p) };
            if let Err(e) = r { b.send(Msg::Toast(false, e.to_string())); }
            b.settle(p.id);
        });
    }
    /// Start listening for the in-game mod of one profile.
    pub(crate) fn open_line(self: &Arc<Self>, p: &Profile, a: &Address, threads: usize) -> Result<Line> {
        let (paths, http, host) = (self.paths.clone(), self.http.clone(), Arc::new(Lobby(self.clone())));
        Line::open(a, if p.companion { Desk::new(paths, http, p.id, threads, host) } else { Desk::menu_only(paths, http, p.id, host) }.handler())
    }
    pub(crate) fn lines(&self) -> std::sync::MutexGuard<'_, std::collections::HashMap<Uuid, Line>> { self.lines.lock().unwrap_or_else(|e| e.into_inner()) }
    pub(crate) fn arrived(&self, id: Uuid, at: &launch::Place) { if let Err(e) = spots::remember(&self.paths, id, at) { northstar_core::logging::warn(format!("last server: {e}")); } }
    pub fn set_place(&self, id: Uuid, at: Option<launch::Place>) { match at { Some(a) => { lock(&self.places).insert(id, a); } None => { lock(&self.places).remove(&id); } } }
    /// Once the game has closed, start it again at the place where the player is now.
    pub fn plan_restart(&self, id: Uuid) -> Result<()> {
        let p = self.fresh(id)?;
        // Whoever asks for this wants changes that failed before to be tried again.
        if pending::load(&self.paths, &p)?.failed.is_some() { pending::retry(&self.paths, &p)?; }
        let place = lock(&self.places).get(&id).cloned();
        lock(&self.again).insert(id, Again { at: Instant::now(), place });
        Ok(())
    }
    /// The same from this window: the game is asked to close, as by the button of its own window.
    pub fn restart(self: &Arc<Self>, id: Uuid) {
        let b = self.clone();
        std::thread::spawn(move || if let Err(e) = b.plan_restart(id).and_then(|_| launch::Running::ask_to_close(&b.paths, id)) { lock(&b.again).remove(&id); b.send(Msg::Toast(false, e.to_string())); });
    }
    /// Whether the game that has just closed should start again, and where.
    pub(crate) fn take_restart(&self, id: Uuid, fine: bool) -> Option<Option<launch::Place>> {
        let a = lock(&self.again).remove(&id)?;
        (fine && a.at.elapsed() < CLOSES_WITHIN).then_some(a.place)
    }
    /// After the game has closed: stop listening, then apply what was chosen while it ran.
    pub(crate) fn hang_up(&self, id: Uuid) {
        self.set_place(id, None);
        // Closing may take a moment, so the list is released first.
        let line = self.lines().remove(&id);
        drop(line);
        Address::forget(&self.paths, id);
        if let Err(e) = self.fresh(id).and_then(|p| self.tidy_up(&p)) { self.send(Msg::Toast(false, e.to_string())); }
        self.settle(id);
    }
    /// Games that were started before the launcher was reopened get their line back.
    pub(crate) fn reconnect(self: &Arc<Self>, start: Option<Start>) {
        for p in profile::load_all(&self.paths).0 {
            let Some(pid) = launch::running_pid(&self.paths, p.id) else {
                if !pending::any(&self.paths, &p) && !rescue::in_safe_mode(&self.paths, &p) && !restore::interrupted(&self.paths, &p) { Address::forget(&self.paths, p.id); continue; }
                // Closed while the launcher was not there.
                let b = self.clone();
                std::thread::spawn(move || b.hang_up(p.id));
                continue;
            };
            if let Some(a) = Address::kept(&self.paths, p.id) {
                match self.open_line(&p, &a, 4) { Ok(l) => { l.allow(pid); self.lines().insert(p.id, l); } Err(e) => northstar_core::logging::warn(format!("in-game screen: {e}")) }
            }
            let (b, start) = (self.clone(), start.clone());
            std::thread::spawn(move || {
                while launch::running_pid(&b.paths, p.id) == Some(pid) { std::thread::sleep(Duration::from_secs(2)); }
                b.hang_up(p.id);
                if let (Some(place), Some(s)) = (b.take_restart(p.id, true), start) { b.launch_at(p, s, place); }
            });
        }
    }
}

#[derive(Clone, Copy)]
pub enum Change { Cancel(Uuid), CancelAll, Retry }

fn names(v: &[String]) -> String { match v { [] => String::new(), [a] => a.clone(), [a, b] => format!("{a} and {b}"), [a, b, r @ ..] => format!("{a}, {b} and {} more", r.len()) } }
impl App {
    pub(crate) fn applied(&mut self, id: Uuid, o: Outcome) {
        let n = self.profile(id).map(|p| p.name.clone()).unwrap_or_default();
        match &o.error {
            Some(e) => self.toast(false, format!("The pending changes of {n} were undone. {e}. Nothing was changed. Open its Mods tab to try again or cancel them.", e = e.trim_end_matches('.'))),
            None => {
                let t: Vec<String> = [("added", &o.added), ("removed", &o.removed)].iter().filter(|x| !x.1.is_empty()).map(|(w, v)| format!("{w} {}", names(v))).collect();
                self.toast(true, format!("{n}: {}.{}", t.join(", "), if o.removed.is_empty() { "" } else { " Removed files are in the profile's backups." }));
            }
        }
    }
    /// What waits for the next restart of this profile.
    pub(crate) fn pending_panel(&mut self, ui: &mut Ui, p: &Profile) {
        let pal = self.pal;
        let Some(q) = self.pending.get(&p.id).filter(|q| !q.is_empty()).cloned() else { return };
        let running = self.running.contains_key(&p.id);
        let (busy, mut act, mut restart) = (self.job_for(p.id).is_some(), None, false);
        let back = match lock(&self.be.places).get(&p.id) { Some(launch::Place::World(w)) => format!(", and goes back to your world “{w}”"), Some(launch::Place::Server(_)) => ", and goes back to the server you are on".into(), None => String::new() };
        card(&pal).stroke(egui::Stroke::new(1.0, if q.failed.is_some() { pal.bad } else { pal.star })).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("{} pending change{}", q.len(), if q.len() == 1 { "" } else { "s" })).font(theme::strong(15.0)));
                if ui.button("Cancel all").accessible_name("Cancel all pending changes").clicked() { act = Some(Change::CancelAll); }
                if !running && primary(ui, &pal, if q.failed.is_some() { "Try again" } else { "Apply now" }).clicked() { act = Some(Change::Retry); }
                if running { ui.add_enabled_ui(!busy, |ui| restart = primary(ui, &pal, "Restart Minecraft now").clicked()); }
            });
            let t = match (&q.failed, running) { (Some(e), _) => format!("The last attempt was undone: {e}. Nothing was changed."), (None, true) => format!("Applied after Minecraft closes and before it starts again. The button does all of that{back}."), _ => "Applied before the next start.".into() };
            ui.add(egui::Label::new(if q.failed.is_some() { RichText::new(t).color(pal.bad) } else { muted(&pal, t) }).wrap());
            let rows = rows(&q);
            egui::ScrollArea::vertical().id_salt("pending").max_height(150.0).show(ui, |ui| for (id, t, w) in rows {
                ui.horizontal(|ui| {
                    if icon_button(ui, &pal, Icon::Close, &format!("Cancel: {t}")).clicked() { act = Some(Change::Cancel(id)); }
                    ui.vertical(|ui| { ui.spacing_mut().item_spacing.y = 0.0; ui.add(egui::Label::new(t).truncate()); ui.add(egui::Label::new(muted(&pal, w)).truncate()); });
                });
            });
        });
        ui.add_space(6.0);
        if let Some(c) = act { self.be.change_queue(p.clone(), c); }
        if restart { self.be.restart(p.id); }
    }
    /// An update of the launcher that is being installed, or that waits for a restart.
    pub(crate) fn update_progress(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        if let Some(j) = self.update_job().cloned() {
            ui.label(RichText::new(format!("Updating to {}", j.title)).font(theme::strong(15.0)));
            ui.label(muted(&pal, &j.stage));
            crate::downloads::progress(ui, &pal, &j, ui.available_width().min(520.0));
            if ui.add_enabled(!j.cancelling, egui::Button::new("Cancel update")).clicked() { self.be.jobs.cancel(j.id); }
        } else if let Some(v) = self.updated.clone() {
            ui.label(RichText::new(format!("NorthstarClient {v} is installed")).font(theme::strong(15.0)));
            let free = self.can_restart();
            ui.add(egui::Label::new(muted(&pal, if free { "It is used the next time NorthstarClient starts. A running game stays open." } else { "It is used the next time NorthstarClient starts. You can restart once the other downloads are finished." })).wrap());
            if ui.add_enabled(free, egui::Button::new("Restart now")).clicked() { let c = ui.ctx().clone(); self.restart_launcher(&c); }
        }
    }
    /// A newer version, or once the question whether to look for them. True while it shows something.
    pub(crate) fn update_card(&mut self, ui: &mut Ui) -> bool {
        if !northstar_core::updates::configured(&self.be.http) { return false; }
        let pal = self.pal;
        if self.updated.is_some() || self.update_job().is_some() {
            card(&pal).stroke(egui::Stroke::new(1.0, pal.star)).show(ui, |ui| { ui.set_width(ui.available_width()); self.update_progress(ui); });
            ui.add_space(12.0);
            return true;
        }
        let found = match &self.release { Some(Ok(Some(r))) if self.settings.deferred_update.as_ref() != Some(&r.version) => Some(r.clone()), _ => None };
        if found.is_none() && (self.settings.update_asked || self.settings.privacy.update_checks) { return false; }
        let mut answer = None;
        card(&pal).stroke(egui::Stroke::new(1.0, if found.is_some() { pal.star } else { pal.line })).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let (title, text, yes, no) = match &found {
                Some(r) => (format!("NorthstarClient {} is available", r.version), r.notes.as_str(), "Update now", "Not now"),
                None => ("Tell you about new versions?".into(), "New versions fix problems and follow changes in Minecraft. If you say yes, NorthstarClient looks for one when it starts, and shows it here. It sends nothing about you, and installs an update only when you press the button. You can change this at any time in Settings › Privacy.", "Yes, tell me", "No thanks"),
            };
            ui.label(RichText::new(title).font(theme::strong(15.0)));
            egui::ScrollArea::vertical().id_salt("release").max_height(140.0).show(ui, |ui| ui.add(egui::Label::new(muted(&pal, text)).wrap()));
            ui.horizontal(|ui| {
                if primary(ui, &pal, yes).clicked() { answer = Some(true); }
                if ui.button(no).clicked() { answer = Some(false); }
            });
        });
        ui.add_space(12.0);
        match (answer, found) {
            (None, _) => {}
            (Some(true), Some(r)) => self.be.download_release(r),
            (Some(false), Some(r)) => { self.settings.deferred_update = Some(r.version); self.save_settings(); }
            (Some(yes), None) => {
                (self.settings.update_asked, self.settings.privacy.update_checks) = (true, yes);
                self.save_settings();
                if yes { self.be.check_release(); }
            }
        }
        true
    }
    /// Said once, after signing in: the badge is on, what it needs, and how to switch it off.
    pub(crate) fn badge_notice(&mut self, ui: &mut Ui) {
        if self.settings.badge_asked || !self.settings.privacy.badges || self.be.http.badges().is_none() || self.accounts.current().is_none() { return; }
        let pal = self.pal;
        let mut answer = None;
        card(&pal).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Your star badge is on").font(theme::strong(15.0)));
            ui.add(egui::Label::new(muted(&pal, "On servers, NorthstarClient players recognise each other by a small path of stars next to their names. For that, a list on the internet says that your player ID is playing, and the launcher looks up the players whose names you see. Anyone who knows your player ID could read it while you play. You can change this at any time in Settings › Privacy.")).wrap());
            ui.horizontal(|ui| {
                if primary(ui, &pal, "Got it").clicked() { answer = Some(true); }
                if ui.button("Switch it off").clicked() { answer = Some(false); }
            });
        });
        ui.add_space(12.0);
        if let Some(yes) = answer {
            (self.settings.badge_asked, self.settings.privacy.badges) = (true, yes);
            self.save_settings();
            if !yes { self.toast(true, "The star badge is off. Nothing about it is sent."); }
        }
    }
    /// The switch for the menu background, in the profile's settings.
    pub(crate) fn menu_row(&mut self, ui: &mut Ui, d: &mut Profile) {
        let pal = self.pal;
        let why = companion::unsupported(d);
        let about = why.clone().unwrap_or_else(|| format!("A night sky behind Minecraft's menus instead of its moving panorama, with buttons to match there and in the pause menu. A button on the title screen swaps between the two, and your choice is kept. Off leaves the menus as Minecraft made them.{}", if d.menu && d.menu_plain { " Right now you have swapped to Minecraft's own." } else { "" }));
        // Shown as off where it can't work. The setting itself stays, for a later change of version.
        let mut none = false;
        ui.add_enabled_ui(why.is_none(), |ui| row(ui, &pal, "NorthstarClient menu background", &about, |ui| switch(ui, &pal, if why.is_none() { &mut d.menu } else { &mut none }, "NorthstarClient menu background")));
    }
    /// The switch for the far view, in the profile's settings. It comes with the memory it needs.
    pub(crate) fn stars_row(&mut self, ui: &mut Ui, d: &mut Profile) {
        let pal = self.pal;
        let why = companion::unsupported(d);
        let most = northstar_core::settings::max_memory_mb(northstar_core::sys::total_memory_mb());
        let (chunks, gb) = (companion::reach(d.memory_mb), |mb: u32| format!("{} GB", mb as f32 / 1024.0));
        let about = why.clone().unwrap_or_else(|| {
            let memory = if d.stars && chunks == 64 { format!(" It uses the {} of memory set above.", gb(d.memory_mb)) }
                else if d.stars { format!(" With the memory limit set above it is {chunks} chunks. All 64 need {}.", gb(companion::FAR_MB)) }
                else if companion::reach(most) < 64 { format!(" All 64 need a memory limit of {}, which is more than this computer can spare. Here it is up to {} chunks.", gb(companion::FAR_MB), companion::reach(most)) }
                else if chunks < 64 { format!(" Switching this on raises the memory limit to {}.", gb(companion::FAR_MB)) } else { String::new() };
            format!("Shows your worlds up to 64 chunks away, twice as far as Minecraft allows. The game gets slower, and land you have not been to takes some minutes to appear. Servers decide themselves how far they send. You can also switch this in the game's Options.{memory}")
        });
        let (mut none, before) = (false, d.stars);
        ui.add_enabled_ui(why.is_none(), |ui| row(ui, &pal, "See the stars", &about, |ui| switch(ui, &pal, if why.is_none() { &mut d.stars } else { &mut none }, "See the stars")));
        if d.stars && !before { d.memory_mb = d.memory_mb.max(companion::FAR_MB.min(most)); }
    }
    /// The switch for visited land on servers. It goes with the far view.
    pub(crate) fn land_row(&mut self, ui: &mut Ui, d: &mut Profile) {
        let pal = self.pal;
        let able = d.stars && companion::unsupported(d).is_none();
        let about = format!("{}On servers, land you have been to stays in view until you leave the server or go to another dimension, up to {} chunks away. It looks as you last saw it, without players or animals. Some servers may not allow this, so read their rules first.", if able { "" } else { "Needs See the stars. " }, companion::reach(d.memory_mb));
        let mut none = false;
        ui.add_enabled_ui(able, |ui| row(ui, &pal, "Keep visited land in view", &about, |ui| switch(ui, &pal, if able { &mut d.keep_land } else { &mut none }, "Keep visited land in view")));
    }
    /// The switch for the practice times, in the profile's settings.
    pub(crate) fn practice_row(&mut self, ui: &mut Ui, d: &mut Profile) {
        let pal = self.pal;
        let why = companion::unsupported(d);
        let about = why.clone().unwrap_or_else(|| "Times your own moves while you play, in your own worlds and on servers: crits, combos, W-taps, stun slams, wind charges, crystals, anchors, totems, carts, rods, buckets, potions, pearls and more. The last times show up for a moment, and Practice in the pause menu, or the Y key, has your best times and every try. It never plays for you and shows nothing about other players. Your times stay in this profile's folder. Some servers have rules about mods, so read them first.".into());
        let mut none = false;
        ui.add_enabled_ui(why.is_none(), |ui| row(ui, &pal, "Practice times", &about, |ui| switch(ui, &pal, if why.is_none() { &mut d.practice } else { &mut none }, "Practice times")));
    }
    /// The switch for the in-game screen, in the profile's settings.
    pub(crate) fn companion_row(&mut self, ui: &mut Ui, d: &mut Profile) {
        let pal = self.pal;
        let why = companion::unsupported(d);
        let about = why.clone().unwrap_or_else(|| "Adds a small Fabric mod by NorthstarClient when the game starts, with a Mods button in the pause and title screens. It can search for mods, download them and queue changes for this profile. Mods change after a restart of Minecraft, never while you play. It talks only to this launcher, on this computer, and is not copied into your mods folder.".into());
        ui.add_enabled_ui(why.is_none() || d.companion, |ui| row(ui, &pal, "In-game mod screen", &about, |ui| switch(ui, &pal, &mut d.companion, "In-game mod screen")));
    }
}
fn rows(q: &Queue) -> Vec<(Uuid, String, String)> {
    let word = |k: ContentKind| match k { ContentKind::Mod => "mods", ContentKind::ResourcePack => "resource packs", _ => "shaders" };
    q.add.iter().map(|a| (a.item.id, format!("Add {} {}", a.item.title, a.item.version), match &a.replaces { Some(r) => format!("{} in {}, replaces {}. {}", a.item.file_name, word(a.item.kind), r.file_name, a.why), None => format!("{} in {}. {}", a.item.file_name, word(a.item.kind), a.why) }))
        .chain(q.remove.iter().map(|r| (r.id, format!("Remove {} {}", r.title, r.version), format!("{} moves to the profile's backups", r.file_name))))
        .chain(q.enable.iter().map(|r| (r.id, format!("Switch on {}", r.title), "Something in this list needs it".into()))).collect()
}
