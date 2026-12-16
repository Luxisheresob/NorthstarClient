//! Safe Mode, restore points, the review of suspected mods, and the cheat client check.
use crate::backend::{Backend, Msg};
use crate::dialogs::{After, Dialog, buttons};
use crate::widgets::*;
use crate::{App, Load, Screen, page, theme};
use egui::{Label, RichText, Ui};
use northstar_core::content::{self, ContentItem};
use northstar_core::guard::{self, Finding, Level};
use northstar_core::jobs::JobKind;
use northstar_core::loaders::LoaderKind;
use northstar_core::pack::{self, Checked, ImportOptions, Portable, Preview, State};
use northstar_core::profile::Profile;
use northstar_core::restore::{self, Point};
use northstar_core::{Error, Result, launch, pending, rescue};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use uuid::Uuid;

/// How a profile is started.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Play { pub threads: usize, /// Without mods.
    pub safe: bool, /// Back up the worlds before Safe Mode opens them without mods.
    pub backup: bool, /// Close the game process to other programs.
    pub keep_out: bool }

/// What the player wants to do with a file that the cheat client check found.
#[derive(Clone)]
pub enum Verdict { Allow(Finding), SwitchOff(Vec<PathBuf>), Forget(String) }

impl Backend {
    pub fn roll_back(self: &Arc<Self>, p: Profile, id: String, config: bool) {
        let b = self.clone();
        self.jobs.spawn(JobKind::Content, Some(p.id), format!("Go back to an earlier state of {}", p.name), false, move |ctx| {
            ctx.stage("Putting the mod list back", 0, 0);
            let mut p = b.fresh(p.id)?;
            let r = restore::roll_back(&b.paths, &mut p, &id, config);
            b.send(Msg::Profile(Box::new(p.clone()), false));
            r?;
            b.send(Msg::Toast(true, format!("{} is back to its earlier state. The state before that is a restore point too.", p.name)));
            Ok(())
        });
    }
    /// Make a restore point because the player asked for one.
    pub fn make_point(self: &Arc<Self>, p: Profile) { self.quick(p, |b, p| restore::create(&b.paths, p, "Made by you").map(|_| Some("Restore point created".into()))); }
    pub fn keep_list(self: &Arc<Self>, p: Profile) { self.quick(p, |b, p| restore::keep(&b.paths, p).map(|_| Some(format!("The current mod list of {} is kept", p.name)))); }
    pub fn judge(self: &Arc<Self>, p: Profile, v: Verdict) {
        self.quick(p, move |b, p| match &v {
            Verdict::Allow(f) => guard::allow(&b.paths, f).map(|_| Some(format!("{} is allowed on this computer", f.file_name()))),
            Verdict::Forget(h) => guard::forget(&b.paths, h).map(|_| None),
            Verdict::SwitchOff(files) => guard::switch_off(&b.paths, p, files).map(|_| Some("Switched off. The files are still in the mods folder.".into())),
        });
    }
    /// A short change to one profile, followed by a fresh look at it.
    fn quick(self: &Arc<Self>, p: Profile, f: impl FnOnce(&Backend, &mut Profile) -> Result<Option<String>> + Send + 'static) {
        let b = self.clone();
        std::thread::spawn(move || {
            let r = b.fresh(p.id).and_then(|mut p| { let r = f(&b, &mut p); b.send(Msg::Profile(Box::new(p), false)); r });
            match r { Ok(Some(t)) => b.send(Msg::Toast(true, t)), Ok(None) => {} Err(e) => b.send(Msg::Toast(false, e.to_string())) }
        });
    }
    pub fn check_mods(self: &Arc<Self>, p: Profile) {
        let b = self.clone();
        std::thread::spawn(move || { let v = guard::check(&b.paths, &p); if v.is_empty() { b.send(Msg::Toast(true, "No known cheat client was found. That does not prove that every mod is harmless.".into())); } else { b.send(Msg::Cheats(p.id, v)); } });
    }
    /// Switch the chosen mods off, then start the profile normally.
    pub fn try_without(self: &Arc<Self>, p: Profile, ids: Vec<Uuid>, start: Option<(Option<String>, String, Play)>) {
        let b = self.clone();
        self.jobs.spawn(JobKind::Content, Some(p.id), format!("Switch off {} mod{} in {}", ids.len(), if ids.len() == 1 { "" } else { "s" }, p.name), false, move |ctx| {
            ctx.stage("Switching mods off", 0, 0);
            let mut p = b.fresh(p.id)?;
            let r = restore::switch_off(&b.paths, &mut p, &ids);
            b.send(Msg::Profile(Box::new(p.clone()), false));
            r?;
            if let Some((account, client, play)) = start.clone() { b.launch(p, account, client, play); }
            Ok(())
        });
    }
    pub fn check_pack(self: &Arc<Self>, v: Preview) {
        let b = self.clone();
        std::thread::spawn(move || { let r = pack::check(&b.http, &b.paths, &v, &Default::default()); b.send(Msg::Checked(v.source, r)); });
    }
    /// Finish what a closed launcher or a power failure left behind. The game is not running.
    pub(crate) fn tidy_up(&self, p: &Profile) -> Result<()> {
        let held = pending::hold();
        if launch::running_pid(&self.paths, p.id).is_some() { return Ok(()); }
        rescue::end(&self.paths, p)?;
        if restore::interrupted(&self.paths, p) { let mut p = p.clone(); restore::recover(&self.paths, &mut p)?; self.send(Msg::Toast(true, format!("Finished going back to the earlier state of {}", p.name))); self.send(Msg::Profile(Box::new(p), false)); }
        drop(held);
        Ok(())
    }
}

/// An import that the player is looking at.
pub struct ImportDraft { pub v: Preview, pub found: Load<Vec<Checked>>, pub settings: bool, /// Also add what is made for another version or loader.
    pub anyway: bool }
impl ImportDraft {
    pub fn new(v: Preview) -> Self { ImportDraft { settings: v.own.as_ref().is_some_and(|o| o.settings.is_some()), v, found: Load::Busy, anyway: false } }
    fn options(&self, memory_mb: u32) -> ImportOptions {
        let skip = self.found.ready().into_iter().flatten().filter(|c| match c.state { State::Ready | State::Bundled => false, State::Incompatible(_) => !self.anyway, State::Unavailable(_) | State::Refused(_) => true }).map(|c| c.path.clone()).collect();
        ImportOptions { memory_mb, settings: self.settings, skip }
    }
}

fn bullets(ui: &mut Ui, pal: &theme::Palette, id: &str, lines: &[String]) {
    egui::ScrollArea::vertical().id_salt(id).max_height(200.0).auto_shrink([false, true]).show(ui, |ui| { for l in lines { ui.add(Label::new(format!("• {l}")).wrap()); } if lines.is_empty() { ui.label(muted(pal, "Nothing is different.")); } });
}
fn several(n: usize, what: &str) -> String { format!("{n} {what}{}", if n == 1 { "" } else { "s" }) }
/// Mods that are still on and need one of the picked ones.
fn left_alone(items: &[ContentItem], picked: &HashSet<Uuid>) -> Vec<String> {
    let gone: Vec<&str> = items.iter().filter(|i| picked.contains(&i.id)).filter_map(|i| i.project_id()).collect();
    items.iter().filter(|i| i.enabled && !picked.contains(&i.id) && i.requires.iter().any(|r| gone.contains(&r.as_str()))).map(|i| i.title.clone()).collect()
}

impl App {
    pub(crate) fn play_with(&self, safe: bool, backup: bool) -> Play { Play { threads: self.threads(), safe, backup, keep_out: self.settings.keep_out } }
    pub(crate) fn open_review(&mut self, id: Uuid) {
        // The likeliest mods are ticked, but only when there is something that went wrong.
        let picked = self.rescue.get(&id).filter(|v| v.state.failed).map(|v| v.mods.iter().filter(|m| !m.why.is_empty()).map(|m| m.id).collect()).unwrap_or_default();
        self.dialog = Some(Dialog::Review { id, picked });
    }
    pub(crate) fn open_safe_mode(&mut self, p: &Profile) {
        let worlds = std::fs::read_dir(p.game_dir(&self.be.paths).join("saves")).is_ok_and(|mut r| r.any(|e| e.is_ok_and(|e| e.path().is_dir())));
        self.dialog = Some(Dialog::SafeMode { id: p.id, worlds, backup: worlds && self.mod_count(p.id) > 0 });
    }
    /// Reminders that belong to the whole profile: an undecided review, or a failed start after a change.
    pub(crate) fn rescue_banner(&mut self, ui: &mut Ui, p: &Profile) {
        let pal = self.pal;
        let Some(v) = self.rescue.get(&p.id).cloned() else { return };
        if self.running.contains_key(&p.id) || self.job_for(p.id).is_some() { return; }
        let frame = card(&pal).stroke(egui::Stroke::new(1.0, pal.star));
        if let Some((pt, diff)) = v.review() {
            frame.show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Keep this mod list?").font(theme::strong(15.0)));
                ui.add(Label::new(muted(&pal, if diff.is_empty() { "The list is the same as before the test.".into() } else { format!("You changed it to find a fault. The original list is still here. Going back would: {}.", diff.iter().take(4).map(|d| first_lower(d)).collect::<Vec<_>>().join(", ")) })).wrap());
                ui.horizontal_wrapped(|ui| {
                    if primary(ui, &pal, "Keep this list").clicked() { self.be.keep_list(p.clone()); }
                    if ui.button("Put the original list back").clicked() { self.be.roll_back(p.clone(), pt.id.clone(), false); }
                    if ui.button("Review mods").clicked() { self.open_review(p.id); }
                });
            });
            ui.add_space(8.0);
        } else if v.state.failed {
            frame.show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("The last start failed").font(theme::strong(15.0)));
                let undo = v.undo();
                ui.add(Label::new(muted(&pal, match undo { Some((pt, _)) => format!("The profile changed shortly before: “{}”.", pt.reason), None => "No mod or pack was changed since the last start that worked.".into() })).wrap());
                ui.horizontal_wrapped(|ui| {
                    if let Some((pt, _)) = undo { if primary(ui, &pal, "See what going back does").clicked() { self.dialog = Some(Dialog::RollBack { id: p.id, point: pt.id.clone(), config: true }); } }
                    if ui.button("Start in Safe Mode").clicked() { self.open_safe_mode(p); }
                    if p.loader.kind != LoaderKind::Vanilla && ui.button("Review mods").clicked() { self.open_review(p.id); }
                });
            });
            ui.add_space(8.0);
        }
    }

    pub(crate) fn rescue_tab(&mut self, ui: &mut Ui, p: &Profile) {
        let pal = self.pal;
        let Some(v) = self.rescue.get(&p.id).cloned() else { ui.spinner(); return };
        let free = !self.running.contains_key(&p.id) && self.job_for(p.id).is_none();
        page(ui, "rescue", |ui| {
            self.rescue_banner(ui, p);
            subheading(ui, "When the game does not start");
            row(ui, &pal, "Safe Mode", "Starts this profile once without any mods. The mod files stay where they are, and the next normal start uses them again.", |ui| if ui.add_enabled(free, egui::Button::new("Start in Safe Mode")).clicked() { self.open_safe_mode(p); });
            if p.loader.kind != LoaderKind::Vanilla { row(ui, &pal, "Find the mod that causes it", "Lists your mods with the likeliest ones first. Switch some off, start again, and decide afterwards which list you keep.", |ui| if ui.add_enabled(free, egui::Button::new("Review mods")).clicked() { self.open_review(p.id); }); }
            subheading(ui, "Restore points");
            ui.add(Label::new(muted(&pal, format!("NorthstarClient makes one before it installs, updates or removes mods and packs. A point holds the mods, packs, mod configs, Minecraft version and loader. Worlds, screenshots and other game options are not part of it. The newest {} are kept.", restore::KEEP))).wrap());
            if ui.add_enabled(free, egui::Button::new("Create a restore point now")).clicked() { self.be.make_point(p.clone()); }
            if v.points.is_empty() { ui.add_space(4.0); ui.label(muted(&pal, "There are no restore points yet.")); }
            for (pt, diff) in &v.points { self.point_row(ui, p, pt, diff, free); }
            self.guard_section(ui, p, free);
        });
    }
    fn point_row(&mut self, ui: &mut Ui, p: &Profile, pt: &Point, diff: &[String], free: bool) {
        let pal = self.pal;
        let mods = pt.items.iter().filter(|i| i.kind == content::ContentKind::Mod && i.on).count();
        let about = format!("{} · Minecraft {} · {} · {} on{} · {}", ago(pt.created), pt.game, pt.loader.label(), several(mods, "mod"), if pt.config { "" } else { " · without configs, they are too large" }, if diff.is_empty() { "same as now".into() } else { several(diff.len(), "difference") });
        row(ui, &pal, &if pt.reason == "Made by you" { pt.reason.clone() } else { format!("Before “{}”", pt.reason) }, &about, |ui| if ui.add_enabled(free, egui::Button::new("Go back")).accessible_name(format!("Go back to before {}, {}", pt.reason, ago(pt.created))).clicked() { self.dialog = Some(Dialog::RollBack { id: p.id, point: pt.id.clone(), config: pt.config }); });
    }
    fn guard_section(&mut self, ui: &mut Ui, p: &Profile, free: bool) {
        let pal = self.pal;
        subheading(ui, "Cheat client protection");
        ui.add(Label::new("Before every normal start, NorthstarClient looks through the mods for cheat clients such as Prestige Client, Meteor, Wurst or LiquidBounce, and does not start the game with one. It also does not install them.").wrap());
        ui.add(Label::new(muted(&pal, "This happens on your computer only, and no file is sent anywhere. New or disguised clients can be missed, so a clean result is no guarantee. Servers use their own rules and checks.")).wrap());
        row(ui, &pal, "Keep other programs out of the game", if self.settings.keep_out { "On. Injectors can't put code into Minecraft, unless they run as administrator. You can change this in Settings › Game." } else { "Off. Any program you run can change the running game. You can change this in Settings › Game." }, |ui| badge(ui, if self.settings.keep_out { "On" } else { "Off" }, if self.settings.keep_out { pal.good } else { pal.warn }));
        if ui.add_enabled(free, egui::Button::new("Check the mods now")).clicked() { self.be.check_mods(p.clone()); }
        for a in self.allowed_mods.clone() { row(ui, &pal, &a.file, &format!("You allowed this file {}. It has functions that cheat clients have.", ago(a.at)), |ui| if ui.button("Stop allowing").accessible_name(format!("Stop allowing {}", a.file)).clicked() { self.be.judge(p.clone(), Verdict::Forget(a.sha512.clone())); }); }
    }

    // ---- dialogs ----
    pub(crate) fn safe_body(&mut self, ui: &mut Ui, id: Uuid, worlds: bool, backup: &mut bool) -> After {
        let pal = self.pal;
        let Some(p) = self.profile(id).cloned() else { return After::Close };
        heading(ui, &format!("Start {} in Safe Mode?", p.name));
        ui.label(format!("Minecraft {} starts once without a mod loader, so none of the {} of this profile is loaded. No file is moved, changed or deleted.", p.game_version, several(self.items(id).iter().filter(|i| i.kind == content::ContentKind::Mod).count(), "mod")));
        ui.add(Label::new(muted(&pal, "Java uses the recommended settings. Game options you change in Safe Mode are put back when you close it.")).wrap());
        if worlds {
            notice(ui, &pal, Icon::Warning, pal.warn, "Don't open a world that uses modded blocks or items. Without the mods, Minecraft removes them from the world for good.");
            ui.checkbox(backup, "Back up the profile and its worlds first");
        }
        let r = buttons(ui, &pal, "Start in Safe Mode", true, false);
        if r == Some(true) { let b = *backup; self.start(id, true, b); return After::Close; }
        if r == Some(false) { After::Close } else { After::Keep }
    }
    pub(crate) fn roll_back_body(&mut self, ui: &mut Ui, id: Uuid, point: &str, config: &mut bool) -> After {
        let pal = self.pal;
        let (Some(p), Some((pt, diff))) = (self.profile(id).cloned(), self.rescue.get(&id).and_then(|v| v.points.iter().find(|x| x.0.id == point)).cloned()) else { return After::Close };
        heading(ui, &format!("Go back to {}?", if pt.reason == "Made by you" { "this restore point".into() } else { format!("before “{}”", pt.reason) }));
        ui.label(muted(&pal, format!("{} · {}", p.name, ago(pt.created))));
        bullets(ui, &pal, "roll-back", &diff);
        if pt.config { ui.checkbox(config, "Also put the mod configs back"); }
        ui.add(Label::new(muted(&pal, "Worlds, screenshots and key binds stay as they are. The current state becomes a restore point first, so you can return to it.")).wrap());
        let r = buttons(ui, &pal, "Go back", true, false);
        if r == Some(true) { self.be.roll_back(p, pt.id, *config); return After::Close; }
        if r == Some(false) { After::Close } else { After::Keep }
    }
    pub(crate) fn review_body(&mut self, ui: &mut Ui, id: Uuid, picked: &mut HashSet<Uuid>) -> After {
        let pal = self.pal;
        let (Some(p), Some(v)) = (self.profile(id).cloned(), self.rescue.get(&id).cloned()) else { return After::Close };
        heading(ui, "Review mods");
        ui.add(Label::new("Tick the mods to switch off for the next start. Their files stay, and the list as it is now is kept until you decide.").wrap());
        if v.mods.is_empty() { ui.label(muted(&pal, "No mod is switched on in this profile.")); }
        let (odd, rest): (Vec<_>, Vec<_>) = v.mods.iter().partition(|m| !m.why.is_empty());
        egui::ScrollArea::vertical().id_salt("review").max_height(340.0).auto_shrink([false, true]).show(ui, |ui| for (title, list) in [("Look at these first", odd), ("Other mods", rest)] {
            if list.is_empty() { continue; }
            subheading(ui, title);
            for m in list {
                let mut on = picked.contains(&m.id);
                if ui.checkbox(&mut on, format!("{} {}", m.title, m.version).trim().to_owned()).changed() { if on { picked.insert(m.id); } else { picked.remove(&m.id); } }
                if !m.why.is_empty() { ui.add(Label::new(muted(&pal, format!("{}.", m.why.join(". ")))).wrap()); }
            }
        });
        picked.retain(|x| v.mods.iter().any(|m| &m.id == x));
        let need = left_alone(self.items(id), picked);
        if !need.is_empty() { notice(ui, &pal, Icon::Warning, pal.warn, &format!("{} need{} something you ticked and may not start without it.", need.join(", "), if need.len() == 1 { "s" } else { "" })); }
        ui.add(Label::new(muted(&pal, "The order is a guess from the last log and your latest changes. It can be wrong.")).wrap());
        let r = buttons(ui, &pal, "Switch off and start", !picked.is_empty(), false);
        if r == Some(true) {
            let who = self.accounts.current().map(|a| a.uuid.clone());
            let start = who.map(|u| (Some(u), self.settings.msa_client_id.clone(), self.play_with(false, false)));
            if start.is_none() { self.toast(true, "The mods are switched off. Sign in to start the profile."); }
            self.be.try_without(p, picked.iter().copied().collect(), start);
            if self.screen == Screen::Crash { self.screen = Screen::Library; }
            return After::Close;
        }
        if r == Some(false) { After::Close } else { After::Keep }
    }
    pub(crate) fn cheats_body(&mut self, ui: &mut Ui, id: Uuid, found: &mut Vec<Finding>) -> After {
        let pal = self.pal;
        let Some(p) = self.profile(id).cloned() else { return After::Close };
        if found.is_empty() { return After::Close; }
        heading(ui, if found.iter().any(|f| f.level == Level::Known) { "A cheat client is in this profile" } else { "This may be a cheat client" });
        ui.label(format!("NorthstarClient does not start {} while {} switched on.", p.name, if found.len() == 1 { "this file is" } else { "these files are" }));
        let mut ok = None;
        for (n, f) in found.iter().enumerate() {
            card(&pal).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(Label::new(RichText::new(f.file_name()).font(theme::strong(15.0))).wrap());
                ui.add(Label::new(format!("{}.", f.why)).wrap());
                if f.level == Level::Suspicious {
                    ui.add(Label::new(muted(&pal, "NorthstarClient can be wrong about this one. Allow it only if you know the mod and the servers you play on permit it.")).wrap());
                    if ui.button("Allow this file").accessible_name(format!("Allow {}", f.file_name())).clicked() { ok = Some(n); }
                }
            });
            ui.add_space(4.0);
        }
        if let Some(n) = ok { let f = found.remove(n); self.be.judge(p, Verdict::Allow(f)); return if found.is_empty() { After::Close } else { After::Keep }; }
        ui.add(Label::new(muted(&pal, "Switching off only renames the files. Nothing is deleted, and nobody is told. If you did not add them yourself, scan your computer for malware: cheat clients from unknown places often steal accounts.")).wrap());
        let r = buttons(ui, &pal, "Switch off", true, false);
        if r == Some(true) { self.be.judge(p, Verdict::SwitchOff(found.iter().map(|f| f.file.clone()).collect())); return After::Close; }
        if r == Some(false) { After::Close } else { After::Keep }
    }
    pub(crate) fn import_body(&mut self, ui: &mut Ui, d: &mut ImportDraft) -> After {
        let pal = self.pal;
        let clean = northstar_core::archive::clean;
        heading(ui, &format!("Import {}", clean(&d.v.index.name)));
        if let Some(s) = &d.v.index.summary { ui.label(clean(s)); }
        ui.label(muted(&pal, format!("Minecraft {} · {} · {} to download", d.v.game, d.v.loader.label(), size(d.v.download_size))));
        match &d.found {
            Load::Ready(list) => {
                let pick = |f: fn(&State) -> bool| list.iter().filter(|c| f(&c.state)).collect::<Vec<_>>();
                let (ready, own) = (pick(|s| *s == State::Ready).len(), pick(|s| *s == State::Bundled).len());
                let mut t = vec![];
                if ready > 0 { t.push(format!("{} from Modrinth, checked for this version", several(ready, "file"))); }
                if own > 0 { t.push(format!("{} that {} part of the pack. Nobody has confirmed where {} from", several(own, "file"), if own == 1 { "is" } else { "are" }, if own == 1 { "it comes" } else { "they come" })); }
                if t.is_empty() { t.push("No mods or packs, only settings".into()); }
                subheading(ui, "Will be added");
                for x in t { ui.add(Label::new(format!("{x}.")).wrap()); }
                let mut group = |title: &str, f: fn(&State) -> bool, color| -> bool {
                    let l = pick(f);
                    if l.is_empty() { return false; }
                    subheading(ui, title);
                    for c in l { if let State::Incompatible(w) | State::Unavailable(w) | State::Refused(w) = &c.state { ui.add(Label::new(RichText::new(&c.title).font(theme::strong(14.0))).wrap()); ui.add(Label::new(RichText::new(format!("{}.", w.trim_end_matches('.'))).color(color)).wrap()); } }
                    true
                };
                group("Blocked", |s| matches!(s, State::Refused(_)), pal.bad);
                group("Not available, left out", |s| matches!(s, State::Unavailable(_)), pal.warn);
                if group(if d.anyway { "Made for something else" } else { "Made for something else, left out" }, |s| matches!(s, State::Incompatible(_)), pal.warn) { ui.checkbox(&mut d.anyway, "Add these anyway. The game may not start."); }
            }
            Load::Failed(e) => { notice(ui, &pal, Icon::Warning, pal.bad, &format!("The pack could not be checked. {e}. {}", e.hint())); if ui.button("Try again").clicked() { d.found = Load::Busy; self.be.check_pack(d.v.clone()); } }
            _ => { ui.horizontal(|ui| { ui.spinner(); ui.label("Asking Modrinth about every file"); }); }
        }
        if let Some(Portable { settings: Some(s), .. }) = &d.v.own {
            subheading(ui, "Settings");
            ui.checkbox(&mut d.settings, "Use the settings from the pack");
            ui.add(Label::new(muted(&pal, format!("Memory limit {:.2} GB, {}{}.", s.memory_mb as f32 / 1024.0, if s.fullscreen { "full screen".into() } else { format!("window {} by {}", s.window.0, s.window.1) }, if s.jvm_args.is_empty() { String::new() } else { format!(", JVM arguments {}", clean(&s.jvm_args)) }))).wrap());
        }
        ui.add_space(4.0);
        notice(ui, &pal, Icon::Warning, pal.warn, "Mods can run any code on your computer. Import packs only from people you trust.");
        ui.label(muted(&pal, "A new profile is created. Your existing profiles are not changed."));
        let r = buttons(ui, &pal, "Import", d.found.ready().is_some(), false);
        if r == Some(true) { self.be.import_pack(d.v.clone(), d.options(self.settings.memory_mb), self.threads()); self.screen = Screen::Downloads; return After::Close; }
        if r == Some(false) { After::Close } else { After::Keep }
    }
    /// The answer to a pack check, if its dialog is still open.
    pub(crate) fn checked(&mut self, f: PathBuf, r: std::result::Result<Vec<Checked>, Error>) { if let Some(Dialog::Import(d)) = &mut self.dialog { if d.v.source == f { d.found = Load::from(r); } } }
}
fn first_lower(t: &str) -> String { let mut c = t.chars(); if ["Put back", "Take out", "Switch ", "Use Mine"].iter().any(|p| t.starts_with(p)) { c.next().map(|x| x.to_lowercase().collect::<String>() + c.as_str()).unwrap_or_default() } else { format!("change {t}") } }
