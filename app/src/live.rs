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
use northstar_core::{Result, cache, guard, launch, rescue, restore};
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

struct Lobby(Arc<Backend>);
impl Host for Lobby {
    fn jobs(&self) -> &Jobs { &self.0.jobs }
    fn icon(&self, url: &str) -> Option<(u32, u32, Vec<u8>)> {
        let i = decode(&self.0.picture(url)?, 64)?;
        Some((i.resolution()[0] as u32, i.resolution()[1] as u32, i.pixels().iter().flat_map(|p| p.to_srgba_unmultiplied()).collect()))
    }
    fn changed(&self, id: Uuid) { self.0.settle(id); }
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
    /// Start listening for the in-game screen of one profile.
    pub(crate) fn open_line(self: &Arc<Self>, id: Uuid, a: &Address, threads: usize) -> Result<Line> {
        Line::open(a, Desk::new(self.paths.clone(), self.http.clone(), id, threads, Arc::new(Lobby(self.clone()))).handler())
    }
    pub(crate) fn lines(&self) -> std::sync::MutexGuard<'_, std::collections::HashMap<Uuid, Line>> { self.lines.lock().unwrap_or_else(|e| e.into_inner()) }
    /// After the game has closed: stop listening, then apply what was chosen while it ran.
    pub(crate) fn hang_up(&self, id: Uuid) {
        // Closing may take a moment, so the list is released first.
        let line = self.lines().remove(&id);
        drop(line);
        Address::forget(&self.paths, id);
        if let Err(e) = self.fresh(id).and_then(|p| self.tidy_up(&p)) { self.send(Msg::Toast(false, e.to_string())); }
        self.settle(id);
    }
    /// Games that were started before the launcher was reopened get their line back.
    pub fn reconnect(self: &Arc<Self>) {
        for p in profile::load_all(&self.paths).0 {
            let Some(pid) = launch::running_pid(&self.paths, p.id) else {
                if !pending::any(&self.paths, &p) && !rescue::in_safe_mode(&self.paths, &p) && !restore::interrupted(&self.paths, &p) { Address::forget(&self.paths, p.id); continue; }
                // Closed while the launcher was not there.
                let b = self.clone();
                std::thread::spawn(move || b.hang_up(p.id));
                continue;
            };
            if let Some(a) = Address::kept(&self.paths, p.id) {
                match self.open_line(p.id, &a, 4) { Ok(l) => { l.allow(pid); self.lines().insert(p.id, l); } Err(e) => northstar_core::logging::warn(format!("in-game screen: {e}")) }
            }
            let b = self.clone();
            std::thread::spawn(move || {
                while launch::running_pid(&b.paths, p.id) == Some(pid) { std::thread::sleep(Duration::from_secs(2)); }
                b.hang_up(p.id);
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
        let mut act = None;
        card(&pal).stroke(egui::Stroke::new(1.0, if q.failed.is_some() { pal.bad } else { pal.star })).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("{} pending change{}", q.len(), if q.len() == 1 { "" } else { "s" })).font(theme::strong(15.0)));
                if ui.button("Cancel all").accessible_name("Cancel all pending changes").clicked() { act = Some(Change::CancelAll); }
                if !running && primary(ui, &pal, if q.failed.is_some() { "Try again" } else { "Apply now" }).clicked() { act = Some(Change::Retry); }
            });
            let t = match (&q.failed, running) { (Some(e), _) => format!("The last attempt was undone: {e}. Nothing was changed."), (None, true) => "Applied after Minecraft closes and before it starts again.".into(), _ => "Applied before the next start.".into() };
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
