//! Bringing instances over from other launchers.
use crate::backend::{Backend, Msg, Pick};
use crate::dialogs::{After, Dialog, buttons};
use crate::widgets::*;
use crate::{App, Load, Screen, theme};
use egui::{Label, RichText, Ui};
use northstar_core::jobs::JobKind;
use northstar_core::migrate::{self, Bring, Found};
use northstar_core::{Result, profile};
use std::path::PathBuf;
use std::sync::Arc;

pub struct Draft { pub found: Load<Vec<(Found, bool)>>, pub opts: Bring }

impl Backend {
    pub fn find_elsewhere(self: &Arc<Self>) {
        let b = self.clone();
        std::thread::spawn(move || {
            let home = b.appdata.lock().unwrap_or_else(|e| e.into_inner()).clone().or_else(|| std::env::var_os("APPDATA").map(PathBuf::from));
            b.send(Msg::Elsewhere(false, Ok(home.map(|h| migrate::find(&h)).unwrap_or_default())));
        });
    }
    pub fn look_elsewhere(self: &Arc<Self>, dir: PathBuf) { let b = self.clone(); std::thread::spawn(move || b.send(Msg::Elsewhere(true, migrate::look(&b.paths, &dir)))); }
    /// `open`: show the new profile afterwards.
    pub fn bring(self: &Arc<Self>, f: Found, o: Bring, memory_mb: u32, open: bool) {
        let b = self.clone();
        self.jobs.spawn(JobKind::Profile, None, format!("Import {} from {}", f.name, f.from), true, move |ctx| {
            let (p, notes) = migrate::bring(&b.http, &b.paths, &profile::load_all(&b.paths).0, &f, o, memory_mb, ctx)?;
            b.send(Msg::Toast(true, format!("{} was imported", p.name)));
            let name = p.name.clone();
            b.send(Msg::Profile(Box::new(p), open));
            if !notes.is_empty() { b.send(Msg::Brought(name, notes)); }
            Ok(())
        });
    }
}

impl App {
    pub(crate) fn open_elsewhere(&mut self) { self.dialog = Some(Dialog::Elsewhere(Box::new(Draft { found: Load::Busy, opts: Bring::default() }))); self.be.find_elsewhere(); }
    pub(crate) fn elsewhere(&mut self, picked: bool, r: Result<Vec<Found>>) {
        let Some(Dialog::Elsewhere(d)) = &mut self.dialog else { return };
        match r {
            Ok(v) => {
                let mut all = match std::mem::replace(&mut d.found, Load::Busy) { Load::Ready(l) => l, _ => vec![] };
                for f in v {
                    match all.iter_mut().find(|x| x.0.dir == f.dir) { Some(x) => x.1 |= picked && x.0.problem.is_none(), None => { let on = picked && f.problem.is_none(); all.push((f, on)); } }
                }
                d.found = Load::Ready(all);
            }
            Err(e) => { if d.found.ready().is_none() { d.found = Load::Ready(vec![]); } self.toast(false, e.to_string()); }
        }
    }
    /// What was left out or switched off, one entry for each imported profile.
    pub(crate) fn brought(&mut self, name: String, notes: Vec<String>) {
        match &mut self.dialog {
            Some(Dialog::Brought(v)) => v.push((name, notes)),
            None => self.dialog = Some(Dialog::Brought(vec![(name, notes)])),
            Some(_) => for n in notes { self.toast(false, format!("{name}: {n}")); },
        }
    }
    pub(crate) fn brought_body(&mut self, ui: &mut Ui, v: &[(String, Vec<String>)]) -> After {
        heading(ui, "Imported, with some differences");
        egui::ScrollArea::vertical().id_salt("brought").max_height(320.0).auto_shrink([false, true]).show(ui, |ui| for (name, notes) in v {
            subheading(ui, name);
            for n in notes { ui.add(Label::new(format!("• {}.", n.trim_end_matches('.'))).wrap()); }
        });
        ui.add_space(12.0);
        if right(ui, |ui| primary(ui, &self.pal, "OK").clicked()) { After::Close } else { After::Keep }
    }

    pub(crate) fn elsewhere_body(&mut self, ui: &mut Ui, d: &mut Draft) -> After {
        let pal = self.pal;
        heading(ui, "Import");
        ui.add(Label::new("Copy whole instances from another launcher: mods, configs, game options, packs, servers and worlds. Nothing changes in the other launcher.").wrap());
        ui.add_space(6.0);
        let mut chosen: Vec<&Found> = vec![];
        match &mut d.found {
            Load::Ready(list) => {
                if list.is_empty() { ui.label(muted(&pal, "No other launcher with instances was found. Choose the folder of an instance instead.")); }
                egui::ScrollArea::vertical().id_salt("elsewhere").max_height(300.0).auto_shrink([false, true]).show(ui, |ui| for (f, on) in list.iter_mut() {
                    let text = RichText::new(&f.name).font(theme::strong(15.0));
                    ui.add_enabled(f.problem.is_none(), egui::Checkbox::new(on, text)).widget_info(|| egui::WidgetInfo::selected(egui::accesskit::Role::CheckBox, f.problem.is_none(), *on, format!("{} from {}", f.name, f.from)));
                    let mut t = vec![f.from.clone()];
                    if !f.game.is_empty() { t.push(format!("Minecraft {}", f.game)); }
                    match &f.problem { Some(p) => t.push(p.clone()), None => { t.push(f.loader.label()); t.push(format!("{} mod{}", f.mods, if f.mods == 1 { "" } else { "s" })); t.push(size(f.size(d.opts))); } }
                    egui::Frame::new().inner_margin(egui::Margin { left: 26, bottom: 6, ..Default::default() }).show(ui, |ui| ui.add(Label::new(muted(&pal, t.join(" · "))).wrap()));
                });
                chosen = list.iter().filter(|x| x.1).map(|x| &x.0).collect();
                let any = |f: fn(&Found) -> u64| chosen.iter().map(|x| f(x)).sum::<u64>();
                let (worlds, shots, land) = (any(|f| f.sizes.worlds), any(|f| f.sizes.screenshots), any(|f| f.sizes.land));
                if worlds + shots + land > 0 { ui.add_space(4.0); subheading(ui, "Also copy"); }
                if worlds > 0 { ui.checkbox(&mut d.opts.worlds, format!("Worlds ({})", size(worlds))); }
                if shots > 0 { ui.checkbox(&mut d.opts.screenshots, format!("Screenshots ({})", size(shots))); }
                if land > 0 { ui.checkbox(&mut d.opts.land, format!("Distant land saved by Voxy or Distant Horizons ({})", size(land))); }
            }
            _ => { ui.horizontal(|ui| { ui.spinner(); ui.label("Looking for other launchers"); }); }
        }
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Choose an instance folder").clicked() { self.be.pick(Pick::Instance, String::new()); }
            if ui.button("Choose a .mrpack file").clicked() { self.be.pick(Pick::Modpack, String::new()); }
        });
        ui.add_space(4.0);
        ui.add(Label::new(muted(&pal, "Accounts, logs and caches stay behind, and cheat clients are left out. Modrinth is asked about the checksums of the files, so that you can update them later. Close the game in the other launcher first.")).wrap());
        let total: u64 = chosen.iter().map(|f| f.size(d.opts)).sum();
        let yes = match chosen.len() { 0 | 1 => "Import".to_owned(), n => format!("Import {n} instances") };
        if !chosen.is_empty() { ui.label(format!("{} will be copied.", size(total))); }
        let r = buttons(ui, &pal, &yes, !chosen.is_empty(), false);
        if r == Some(true) {
            let one = chosen.len() == 1;
            for f in chosen { self.be.bring(f.clone(), d.opts, self.settings.memory_mb, one); }
            self.screen = Screen::Downloads;
            return After::Close;
        }
        if r == Some(false) { After::Close } else { After::Keep }
    }
}
