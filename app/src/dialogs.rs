//! Every question NorthstarClient asks before it changes something.
use crate::backend::Pick;
use crate::discover::Ticked;
use crate::widgets::*;
use crate::{App, Load, Screen, theme};
use egui::{ComboBox, Context, RichText, TextEdit, Ui};
use northstar_core::Error;
use northstar_core::backup;
use northstar_core::content::{ContentKind, LocalFile, Provider};
use northstar_core::renderer::Check;
use northstar_core::loaders::{self, Loader, LoaderKind};
use northstar_core::modrinth::{Plan, Reason, Request};
use northstar_core::mojang::{JavaReq, VersionKind};
use crate::rescue_view::{ImportDraft, Play};
use northstar_core::guard::Finding;
use northstar_core::pack::ExportOptions;
use northstar_core::profile::{self, NewProfile};
use std::collections::HashSet;
use std::path::PathBuf;
use uuid::Uuid;

pub struct NewDraft { pub name: String, pub version: String, pub snapshots: bool, pub loader: LoaderKind, pub loader_version: Option<String>, pub dir: Option<PathBuf>, pub memory: u32, /// Continue with the VulkanMod checks after creation.
    pub vulkan: bool, pub error: Option<String>, focused: bool }
pub struct PlanDraft { pub profile: Uuid, pub from: Provider, /// What was ticked in Discover, when this is a batch.
    pub batch: Vec<Ticked>, pub kind: ContentKind, pub requests: Vec<Request>, pub extra: Vec<String>, pub plan: Load<Plan>, pub seq: u64 }

pub enum Dialog {
    New(Box<NewDraft>),
    Duplicate { id: Uuid, name: String, worlds: bool },
    Rename { id: Uuid, name: String },
    Delete { id: Uuid, backup: bool },
    Backup { id: Uuid, worlds: bool },
    Restore { file: PathBuf, info: backup::Info },
    DeleteBackup(Box<backup::Found>),
    Vulkan { id: Uuid, check: Box<Check>, copy: bool },
    RemoveItem { profile: Uuid, item: Uuid },
    RemoveItems { profile: Uuid, items: Vec<Uuid> },
    Export { id: Uuid, opts: ExportOptions },
    Import(Box<ImportDraft>),
    Elsewhere(Box<crate::elsewhere_view::Draft>),
    Brought(Vec<(String, Vec<String>)>),
    SafeMode { id: Uuid, worlds: bool, backup: bool },
    RollBack { id: Uuid, point: String, config: bool },
    Review { id: Uuid, picked: HashSet<Uuid> },
    Cheats { id: Uuid, found: Vec<Finding> },
    Local(Box<LocalFile>),
    Refused(Error),
    Plan(Box<PlanDraft>),
    SignInFirst(Uuid),
    NeedJava { id: Uuid, req: JavaReq, message: String, play: Play },
    ForceClose(Uuid),
    Preset { id: Uuid, index: usize },
    RemoveAccount(String),
}

pub(crate) enum After { Keep, Close }

/// Confirm and cancel buttons, right-aligned, with the confirming one last in reading order.
pub(crate) fn buttons(ui: &mut Ui, p: &theme::Palette, yes: &str, ok: bool, dangerous: bool) -> Option<bool> {
    ui.add_space(12.0);
    right(ui, |ui| {
        let y = if dangerous { danger(ui, p, yes) } else { primary_if(ui, p, ok, yes) };
        if y.clicked() { Some(true) } else if ui.button("Cancel").clicked() { Some(false) } else { None }
    })
}

impl App {
    pub fn new_profile(&mut self) {
        let version = self.manifest.ready().map(|m| m.0.latest.release.clone()).unwrap_or_default();
        self.dialog = Some(Dialog::New(Box::new(NewDraft { name: String::new(), version, snapshots: self.settings.show_snapshots, loader: LoaderKind::Vanilla, loader_version: None, dir: None, memory: self.settings.memory_mb, vulkan: false, error: None, focused: false })));
    }
    pub fn open_plan(&mut self, profile: Uuid, from: Provider, kind: ContentKind, requests: Vec<Request>) {
        let mut d = PlanDraft { profile, from, batch: vec![], kind, requests, extra: vec![], plan: Load::Busy, seq: 0 };
        self.run_plan(&mut d);
        self.dialog = Some(Dialog::Plan(Box::new(d)));
    }
    pub fn open_batch(&mut self, profile: Uuid, kind: ContentKind, batch: Vec<Ticked>) {
        let mut d = PlanDraft { profile, from: Provider::Modrinth, batch, kind, requests: vec![], extra: vec![], plan: Load::Busy, seq: 0 };
        self.run_plan(&mut d);
        self.dialog = Some(Dialog::Plan(Box::new(d)));
    }
    fn run_plan(&mut self, d: &mut PlanDraft) {
        let Some(p) = self.profile(d.profile).cloned() else { return };
        self.discover.seq += 1;
        d.seq = self.discover.seq;
        d.plan = Load::Busy;
        let reqs = d.requests.iter().cloned().chain(d.extra.iter().map(|e| Request { project: e.clone(), version: None })).collect();
        self.be.plan(d.seq, p, d.kind, d.batch.iter().map(|x| x.choice.clone()).collect(), reqs);
    }

    pub(crate) fn dialogs(&mut self, ctx: &Context) {
        let Some(mut d) = self.dialog.take() else { return };
        let frame = egui::Frame::new().fill(self.pal.panel).stroke(egui::Stroke::new(1.0, self.pal.line)).corner_radius(12).inner_margin(24);
        let width: f32 = match d { Dialog::New(_) | Dialog::Plan(_) | Dialog::Local(_) | Dialog::Preset { .. } | Dialog::Vulkan { .. } | Dialog::Import(_) | Dialog::Elsewhere(_) | Dialog::Review { .. } => 600.0, _ => 480.0 };
        let r = egui::Modal::new(egui::Id::unique("dialog")).frame(frame).show(ctx, |ui| {
            ui.set_width(width.min(ctx.content_rect().width() - 100.0));
            let max = ctx.content_rect().height() - 110.0;
            egui::ScrollArea::vertical().max_height(max).min_scrolled_height(max).show(ui, |ui| egui::Frame::new().inner_margin(egui::Margin { right: 10, ..Default::default() }).show(ui, |ui| self.dialog_body(ui, &mut d)).inner).inner
        });
        let after = if r.should_close() { After::Close } else { r.inner };
        match after {
            // A button inside may have opened another dialog, for example after picking a file.
            After::Keep => if self.dialog.is_none() { self.dialog = Some(d) },
            After::Close => {}
        }
    }

    fn dialog_body(&mut self, ui: &mut Ui, d: &mut Dialog) -> After {
        let pal = self.pal;
        let done = |r: Option<bool>| if r == Some(false) { After::Close } else { After::Keep };
        match d {
            Dialog::New(n) => self.new_body(ui, n),
            Dialog::Plan(d) => self.plan_body(ui, d),
            Dialog::Duplicate { id, name, worlds } => {
                heading(ui, "Duplicate profile");
                let l = ui.label("Name of the copy");
                ui.add(TextEdit::singleline(name).desired_width(f32::INFINITY).char_limit(60)).labelled_by(l.id);
                ui.label(muted(&pal, "Mods, configs, resource packs, options and the server list are copied. Screenshots and logs are not."));
                ui.checkbox(worlds, "Also copy worlds");
                let ok = profile::check_name(name).is_ok();
                let r = buttons(ui, &pal, "Duplicate", ok, false);
                if r == Some(true) { if let Some(p) = self.profile(*id).cloned() { self.be.duplicate(p, name.clone(), *worlds); } return After::Close; }
                done(r)
            }
            Dialog::Rename { id, name } => {
                heading(ui, "Rename profile");
                let l = ui.label("New name");
                let r = ui.add(TextEdit::singleline(name).desired_width(f32::INFINITY).char_limit(60)).labelled_by(l.id);
                let go = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let used = self.profiles.iter().any(|q| q.id != *id && q.name.eq_ignore_ascii_case(name.trim()));
                if used { ui.label(RichText::new("Another profile already has this name.").color(pal.warn)); }
                ui.label(muted(&pal, "Only the name changes. Folders, worlds and mods stay where they are."));
                let ok = profile::check_name(name).is_ok() && !used;
                let r = buttons(ui, &pal, "Rename", ok, false);
                if ok && (go || r == Some(true)) { if let Some(mut p) = self.profile(*id).cloned() { p.name = name.trim().into(); self.store(p); } return After::Close; }
                done(r)
            }
            Dialog::Backup { id, worlds } => {
                let Some(p) = self.profile(*id).cloned() else { return After::Close };
                heading(ui, &format!("Back up {}", p.name));
                ui.label("Saves mods, configs, packs, shaders, options and the server list in one ZIP file. You find it in Settings › Storage, where it can be restored as a new profile.");
                ui.checkbox(worlds, "Include worlds");
                ui.label(muted(&pal, "Screenshots and logs are not included. The server list contains addresses, so think before you share a backup."));
                let r = buttons(ui, &pal, "Create backup", true, false);
                if r == Some(true) { self.be.backup(p, *worlds, false); return After::Close; }
                done(r)
            }
            Dialog::Restore { file, info } => {
                heading(ui, "Restore this backup?");
                egui::Grid::new("restore").num_columns(2).spacing([18.0, 6.0]).show(ui, |ui| for (k, v) in [("Profile", northstar_core::archive::clean(&info.name)), ("Minecraft", format!("{} · {}", northstar_core::archive::clean(&info.game_version), northstar_core::archive::clean(&info.loader))), ("Made", ago(info.created)), ("Worlds", if info.worlds { "Included".into() } else { "Not included".into() }), ("File", file.display().to_string())] { ui.label(muted(&pal, k)); ui.add(egui::Label::new(v).wrap()); ui.end_row(); });
                ui.label("A new profile is created. Nothing that you have now is replaced.");
                notice(ui, &pal, Icon::Warning, pal.warn, "Mods can run any code on your computer. Restore only backups that you made or trust.");
                let r = buttons(ui, &pal, "Restore", true, false);
                if r == Some(true) { self.be.restore(file.clone()); self.screen = Screen::Downloads; return After::Close; }
                done(r)
            }
            Dialog::DeleteBackup(f) => {
                heading(ui, &format!("Delete the backup of {}?", f.info.name));
                ui.label(format!("The file ({}) from {} moves to the Windows recycle bin.", size(f.size), ago(f.info.created)));
                let r = buttons(ui, &pal, "Move to recycle bin", true, true);
                if r == Some(true) { self.be.delete_backup((**f).clone()); return After::Close; }
                done(r)
            }
            Dialog::Vulkan { id, check, copy } => {
                let (Some(p), Some(v)) = (self.profile(*id).cloned(), check.version.clone()) else { return After::Close };
                heading(ui, "Switch to VulkanMod?");
                ui.label(format!("VulkanMod {} from Modrinth replaces the renderer of {}.", v.version_number, if *copy { "a copy of this profile" } else { "this profile" }));
                ui.checkbox(copy, "Work on a copy and leave this profile as it is (recommended)");
                ui.label(muted(&pal, if *copy { "The copy gets the same mods, configs and options, but no worlds." } else { "The current mod list is saved first, so you can go back with one click." }));
                notice(ui, &pal, Icon::Warning, pal.warn, "Experimental. The game may run faster, slower or not start at all. Mods that use OpenGL directly can fail.");
                if !check.conflicts.is_empty() { subheading(ui, "Will be switched off"); for (_, n, w) in &check.conflicts { ui.add(egui::Label::new(format!("{n}: {w}.")).wrap()); } }
                if !check.unverified.is_empty() { subheading(ui, "Not verified"); ui.add(egui::Label::new(muted(&pal, format!("{}. Nobody has stated whether these work with VulkanMod.", check.unverified.join(", ")))).wrap()); }
                let r = buttons(ui, &pal, "Switch to VulkanMod", check.possible(), false);
                if r == Some(true) { self.be.enable_vulkan(p, (**check).clone(), *copy, self.threads()); return After::Close; }
                done(r)
            }
            Dialog::Delete { id, backup } => {
                let Some(p) = self.profile(*id).cloned() else { return After::Close };
                heading(ui, &format!("Delete {}?", p.name));
                let worlds = std::fs::read_dir(p.game_dir(&self.be.paths).join("saves")).map(|r| r.flatten().filter(|e| e.path().is_dir()).count()).unwrap_or(0);
                let n = |k| self.items(p.id).iter().filter(|i| i.kind == k).count();
                let shots = std::fs::read_dir(p.game_dir(&self.be.paths).join("screenshots")).map(|r| r.flatten().count()).unwrap_or(0);
                ui.label(muted(&pal, format!("Contains {} mods, {} resource packs, {} shader packs, {worlds} worlds and {shots} screenshots.", n(ContentKind::Mod), n(ContentKind::ResourcePack), n(ContentKind::Shader))));
                match &p.custom_dir {
                    Some(d) => { ui.label("The profile is removed from NorthstarClient and its list entry goes to the Windows recycle bin."); ui.label(format!("Your game folder stays where it is: {}", d.display())); }
                    None => {
                        ui.label("The whole profile moves to the Windows recycle bin, including its mods, settings, screenshots and worlds. You can restore it from there until the bin is emptied.");
                        if worlds > 0 { ui.add_space(4.0); notice(ui, &pal, Icon::Warning, pal.warn, &format!("This profile contains {worlds} world{}.", if worlds == 1 { "" } else { "s" })); }
                    }
                }
                ui.checkbox(backup, "Create a backup with worlds first");
                let r = buttons(ui, &pal, "Move to recycle bin", true, true);
                if r == Some(true) { if *backup { self.be.backup(p, true, true); } else { self.be.delete(p); } return After::Close; }
                done(r)
            }
            Dialog::RemoveItem { profile, item } => {
                let items = self.items(*profile).to_vec();
                let (Some(i), Some(p)) = (items.iter().find(|i| i.id == *item), self.profile(*profile).cloned()) else { return After::Close };
                heading(ui, &format!("Remove {}?", i.title));
                let users: Vec<_> = i.project_id().map(|pid| items.iter().filter(|o| o.enabled && o.id != i.id && o.requires.iter().any(|r| r == pid)).map(|o| o.title.as_str()).collect()).unwrap_or_default();
                if !users.is_empty() { notice(ui, &pal, Icon::Warning, pal.warn, &format!("Needed by {}. The game may not start without it.", users.join(", "))); }
                let live = self.running.contains_key(profile);
                ui.label(if live { "Minecraft has the file open, so it is removed after the game closes. It is kept in the profile's backups, and its config files stay." } else { "The file moves to the recycle bin, and a restore point is made first. Its config files stay in the profile." });
                let r = buttons(ui, &pal, if live { "Queue removal" } else { "Remove" }, true, true);
                if r == Some(true) && live { self.be.queue_removal(p, vec![*item]); return After::Close; }
                if r == Some(true) { self.be.remove_items(p, vec![*item]); return After::Close; }
                done(r)
            }
            Dialog::RemoveItems { profile, items } => {
                let all = self.items(*profile).to_vec();
                let Some(p) = self.profile(*profile).cloned() else { return After::Close };
                let gone: Vec<_> = all.iter().filter(|i| items.contains(&i.id)).collect();
                if gone.is_empty() { return After::Close; }
                heading(ui, &format!("Delete {} selected item{}?", gone.len(), if gone.len() == 1 { "" } else { "s" }));
                ui.label(format!("These are removed from {}:", p.name));
                for i in &gone { ui.add(egui::Label::new(format!("• {} {}", i.title, i.version)).wrap()); }
                let users: Vec<_> = all.iter().filter(|o| o.enabled && !items.contains(&o.id) && gone.iter().any(|g| g.project_id().is_some_and(|x| o.requires.iter().any(|r| r == x)))).map(|o| o.title.as_str()).collect();
                if !users.is_empty() { notice(ui, &pal, Icon::Warning, pal.warn, &format!("{} still need{} something from this list. The game may not start without it.", users.join(", "), if users.len() == 1 { "s" } else { "" })); }
                let live = self.running.contains_key(profile);
                ui.label(if live { "Minecraft has these files open, so they are removed after the game closes. They are kept in the profile's backups." } else { "The files move to the recycle bin. Configs, worlds and everything else in the profile stay. A restore point is made first, so you can go back on the Rescue tab." });
                let r = buttons(ui, &pal, if live { "Queue removal" } else { "Delete selected" }, true, true);
                if r == Some(true) { let ids = gone.iter().map(|i| i.id).collect(); if live { self.be.queue_removal(p, ids) } else { self.be.remove_items(p, ids) } self.details.picked.clear(); return After::Close; }
                done(r)
            }
            Dialog::Export { id, opts } => {
                let Some(p) = self.profile(*id).cloned() else { return After::Close };
                heading(ui, &format!("Export {}", p.name));
                ui.label("Creates a .mrpack file that NorthstarClient and other launchers with Modrinth support can import. Mods from Modrinth are stored as links, not copies.");
                ui.add_space(4.0);
                ui.checkbox(&mut opts.settings, "Include memory, window and Java settings");
                ui.checkbox(&mut opts.configs, "Include mod configs");
                ui.checkbox(&mut opts.local_files, "Include files that are not from Modrinth");
                ui.label(muted(&pal, "Check that you are allowed to share those files before you pass the pack on."));
                ui.checkbox(&mut opts.options, "Include my game options and key binds");
                ui.label(muted(&pal, "Game options can contain the address of the last server you joined."));
                ui.add_space(4.0);
                ui.checkbox(&mut opts.worlds, "Include my worlds");
                ui.add(egui::Label::new(muted(&pal, "Worlds can be large and show where you have built. Leave them out unless the other person needs them.")).wrap());
                ui.add_space(4.0);
                ui.add(egui::Label::new(muted(&pal, "Always included: the Minecraft version, the loader, and the lists of mods, resource packs and shaders. Never included: your account, sign-in tokens, screenshots, logs and the server list.")).wrap());
                let r = buttons(ui, &pal, "Choose where to save", true, false);
                if r == Some(true) { self.be.pick(Pick::ExportTo(*id), p.name); }
                done(r)
            }
            Dialog::Import(d) => self.import_body(ui, d),
            Dialog::Elsewhere(d) => self.elsewhere_body(ui, d),
            Dialog::Brought(v) => self.brought_body(ui, v),
            Dialog::SafeMode { id, worlds, backup } => self.safe_body(ui, *id, *worlds, backup),
            Dialog::RollBack { id, point, config } => self.roll_back_body(ui, *id, point, config),
            Dialog::Review { id, picked } => self.review_body(ui, *id, picked),
            Dialog::Cheats { id, found } => self.cheats_body(ui, *id, found),
            Dialog::Local(l) => {
                let Some(p) = self.details.id.and_then(|i| self.profile(i)).cloned() else { return After::Close };
                heading(ui, &format!("Add {}?", l.title));
                egui::Grid::new("local-file").num_columns(2).spacing([18.0, 6.0]).show(ui, |ui| {
                    for (k, v) in [("File", l.file_name.clone()), ("Version", if l.version.is_empty() { "Not stated".into() } else { l.version.clone() }), ("Size", format!("{} in {} files", size(l.size), l.report.files)), ("Goes to", l.destination.display().to_string())] { ui.label(muted(&pal, k)); ui.add(egui::Label::new(v).wrap()); ui.end_row(); }
                });
                if let Some(d) = l.report.pack_meta.as_ref().map(|m| &m.description).filter(|d| !d.is_empty()) { ui.label(muted(&pal, d)); }
                ui.add_space(4.0);
                for w in &l.warnings { notice(ui, &pal, Icon::Warning, pal.warn, w); }
                if l.kind != ContentKind::Mod { ui.label(muted(&pal, "Added packs are off until you switch them on.")); }
                let r = buttons(ui, &pal, &format!("Add to {}", p.name.chars().take(24).collect::<String>()), true, false);
                if r == Some(true) { self.be.install_local(p, (**l).clone()); return After::Close; }
                done(r)
            }
            Dialog::Refused(e) => {
                heading(ui, "This file can't be added");
                ui.label(e.to_string());
                ui.label(muted(&pal, e.hint()));
                ui.add_space(12.0);
                if right(ui, |ui| ui.button("Close").clicked()) { After::Close } else { After::Keep }
            }
            Dialog::SignInFirst(id) => {
                heading(ui, "Sign in to play");
                ui.label("Minecraft needs a Microsoft account that owns the Java Edition. You sign in on Microsoft's own website, and NorthstarClient never sees your password.");
                ui.label(muted(&pal, "You can already download the game files, so that the first start is quicker."));
                ui.add_space(12.0);
                let mut out = After::Keep;
                right(ui, |ui| {
                    if primary(ui, &pal, "Set up sign-in").clicked() { self.settings_view.category = crate::settings_view::Category::Accounts; self.settings_view.search.clear(); self.screen = Screen::Settings; out = After::Close; }
                    if ui.button("Download game files").clicked() { if let Some(p) = self.profile(*id).cloned() { self.be.prepare(p, self.threads(), false); } out = After::Close; }
                    if ui.button("Cancel").clicked() { out = After::Close; }
                });
                out
            }
            Dialog::NeedJava { id, req, message, play } => {
                heading(ui, &format!("Java {} is needed", req.major_version));
                ui.label(message.as_str());
                ui.label("NorthstarClient can download the Java that Mojang provides for this version. It goes into NorthstarClient's own folder and does not change the Java settings of Windows or other programs.");
                ui.add_space(12.0);
                let mut out = After::Keep;
                let p = self.profile(*id).cloned();
                right(ui, |ui| {
                    if primary(ui, &pal, "Download and play").clicked() {
                        if let Some(mut p) = p.clone() {
                            if !play.safe { p.java = northstar_core::java::JavaChoice::Auto; self.store(p.clone()); }
                            self.be.install_java(req.component.clone(), req.major_version, self.threads(), Some((p, self.accounts.selected.clone(), self.settings.client_id(), *play)));
                        }
                        out = After::Close;
                    }
                    if ui.button("Choose installed Java").clicked() { self.be.pick(Pick::JavaFolder(*id), String::new()); out = After::Close; }
                    if ui.button("Cancel").clicked() { out = After::Close; }
                });
                out
            }
            Dialog::ForceClose(id) => {
                heading(ui, "Force Minecraft to close?");
                ui.label("The game ends immediately. Anything since the last save is lost, so use this only when it no longer reacts.");
                let r = buttons(ui, &pal, "Force close", true, true);
                if r == Some(true) { self.be.force_close(*id); return After::Close; }
                done(r)
            }
            Dialog::Preset { id, index } => {
                let Some(mut p) = self.profile(*id).cloned() else { return After::Close };
                let preset = &northstar_core::options::PRESETS[*index];
                let now = northstar_core::options::load(&self.be.paths, &p);
                heading(ui, &format!("Apply {} to {}?", preset.name, p.name));
                ui.label(preset.about);
                egui::Grid::new("preset").num_columns(3).spacing([28.0, 6.0]).show(ui, |ui| {
                    for h in ["Setting", "Now", "Preset"] { ui.label(muted(&pal, h)); }
                    ui.end_row();
                    for (k, v) in preset.values {
                        let known = northstar_core::options::VIDEO.iter().find(|x| x.key == *k).unwrap();
                        let old = now.get(k);
                        ui.label(known.label);
                        ui.label(muted(&pal, old.map(|o| crate::settings_view::show_value(known, o)).unwrap_or_else(|| "Game default".into())));
                        ui.label(RichText::new(crate::settings_view::show_value(known, v)).color(if old == Some(*v) { pal.muted } else { pal.star }));
                        ui.end_row();
                    }
                });
                ui.label(muted(&pal, "The current options file is backed up first. How much this helps depends on your computer, so compare with the F3 screen in the game."));
                let r = buttons(ui, &pal, "Apply", true, false);
                if r == Some(true) {
                    let e: Vec<_> = preset.values.iter().map(|(k, v)| (k.to_string(), Some(v.to_string()))).collect();
                    let x = northstar_core::options::change(&self.be.paths, &mut p, &e);
                    if self.report(x).is_some() { self.upsert(p); self.toast(true, format!("{} applied", preset.name)); }
                    return After::Close;
                }
                done(r)
            }
            Dialog::RemoveAccount(uuid) => {
                let Some(a) = self.accounts.list.iter().find(|a| &a.uuid == uuid).cloned() else { return After::Close };
                heading(ui, &format!("Remove {}?", a.name));
                ui.label("NorthstarClient deletes the saved sign-in from Windows Credential Manager. Your Microsoft account and your worlds are not affected.");
                let r = buttons(ui, &pal, "Sign out and remove", true, true);
                if r == Some(true) {
                    let x = self.be.forget(uuid);
                    if self.report(x).is_some() { self.accounts.remove(uuid); let s = self.accounts.save(&self.be.paths); self.report(s); self.toast(true, format!("{} was signed out", a.name)); }
                    return After::Close;
                }
                done(r)
            }
        }
    }

    fn new_body(&mut self, ui: &mut Ui, n: &mut NewDraft) -> After {
        let pal = self.pal;
        heading(ui, "New profile");
        let l = ui.label("Name");
        let r = ui.add(TextEdit::singleline(&mut n.name).desired_width(f32::INFINITY).char_limit(60).hint_text("For example: Building with friends")).labelled_by(l.id);
        if !n.focused { r.request_focus(); n.focused = true; }
        ui.add_space(4.0);
        match &self.manifest {
            Load::Ready((m, _)) => {
                if n.version.is_empty() { n.version = m.latest.release.clone(); }
                let l = ui.label("Minecraft version");
                let mut changed = false;
                ui.horizontal(|ui| {
                    let label = m.find(&n.version).map(version_label).unwrap_or_default();
                    ComboBox::from_id_salt("version").selected_text(label).width(240.0).height(320.0).show_ui(ui, |ui| {
                        for v in m.listed(n.snapshots) { changed |= ui.selectable_value(&mut n.version, v.id.clone(), version_label(v)).clicked(); }
                    }).response.labelled_by(l.id);
                    ui.checkbox(&mut n.snapshots, "Show snapshots").on_hover_text("Unfinished test versions. Worlds opened in them may not work in releases.");
                });
                if changed { n.loader_version = None; }
                if m.find(&n.version).is_some_and(|v| v.kind == VersionKind::Snapshot) { notice(ui, &pal, Icon::Warning, pal.warn, "Snapshots are unfinished test versions. Don't open worlds you care about."); }
            }
            Load::Failed(e) => {
                let t = format!("The version list could not be loaded. {e}");
                notice(ui, &pal, Icon::Warning, pal.warn, &t);
                if ui.button("Try again").clicked() { self.manifest = Load::Busy; self.be.load_manifest(true); }
            }
            _ => { ui.horizontal(|ui| { ui.spinner(); ui.label("Loading the version list"); }); }
        }
        ui.add_space(4.0);
        ui.label("Mod loader");
        ui.horizontal(|ui| for k in LoaderKind::ALL { if ui.add(egui::Button::selectable(n.loader == k, k.name()).frame_when_inactive(true)).clicked() { n.loader = k; n.loader_version = None; } });
        let mut ready = !n.version.is_empty() && self.manifest.ready().is_some();
        if n.loader == LoaderKind::Vanilla { ui.label(muted(&pal, "Plain Minecraft. Resource packs work, mods need Fabric or Quilt.")); } else {
            ready &= self.loader_picker(ui, n.loader, &n.version, &mut n.loader_version);
        }
        if crate::performance::offers_vulkan(n.loader) { ui.checkbox(&mut n.vulkan, "Look into VulkanMod afterwards (experimental renderer)").on_hover_text("Opens the Performance page, which checks your graphics card and whether a release for this version exists. Nothing is installed without asking."); }
        ui.add_space(4.0);
        ui.label("Game folder");
        ui.horizontal_wrapped(|ui| {
            match &n.dir { None => ui.label(muted(&pal, "Managed by NorthstarClient (recommended)")), Some(d) => ui.label(muted(&pal, d.display().to_string())) };
            if ui.button("Choose folder").on_hover_text("Pick an empty folder outside NorthstarClient's data").clicked() { self.be.pick(Pick::GameFolder, String::new()); }
            if n.dir.is_some() && ui.button("Use managed folder").clicked() { n.dir = None; }
        });
        ui.add_space(4.0);
        memory_slider(ui, &pal, &mut n.memory);
        if let Some(d) = &n.dir { if let Err(e) = profile::check_custom_dir(&self.be.paths, &self.profiles, d, None) { n.error = Some(e.to_string()); } else { n.error = None; } } else { n.error = None; }
        if let Some(e) = &n.error { notice(ui, &pal, Icon::Warning, pal.bad, e); }
        let name_ok = !n.name.trim().is_empty();
        if !name_ok { ui.label(muted(&pal, "Enter a name to continue.")); }
        let r = buttons(ui, &pal, "Create profile", ready && name_ok && n.error.is_none(), false);
        if r == Some(true) {
            let snapshot = self.manifest.ready().and_then(|m| m.0.find(&n.version)).is_some_and(|v| v.kind != VersionKind::Release);
            let res = profile::create(&self.be.paths, &self.profiles, NewProfile { name: n.name.clone(), game_version: n.version.clone(), snapshot, loader: Loader { kind: n.loader, version: n.loader_version.clone().unwrap_or_default() }, custom_dir: n.dir.clone(), memory_mb: n.memory, jvm_args: self.settings.jvm_args.clone(), window: self.settings.window, fullscreen: self.settings.fullscreen });
            if let Some(p) = self.report(res) { let id = p.id; self.upsert(p.clone()); self.refresh_content(&p); self.select(id); self.screen = Screen::Library; if n.vulkan && crate::performance::offers_vulkan(n.loader) { self.performance.section = crate::performance::Section::Renderer; self.screen = Screen::Performance; } self.toast(true, format!("{} is ready", p.name)); }
            return After::Close;
        }
        if r == Some(false) { After::Close } else { After::Keep }
    }

    /// Returns false while no usable loader version is selected.
    pub(crate) fn loader_picker(&mut self, ui: &mut Ui, kind: LoaderKind, game: &str, chosen: &mut Option<String>) -> bool {
        let pal = self.pal;
        self.need_loaders(kind, game);
        let key = (kind, game.to_owned());
        match self.loaders.get(&key) {
            Some(Load::Ready(v)) if v.is_empty() => { notice(ui, &pal, Icon::Warning, pal.warn, &format!("{} does not support Minecraft {game} yet.", kind.name())); false }
            Some(Load::Ready(v)) => {
                let rec = loaders::recommended(v).unwrap().version.clone();
                let cur = chosen.get_or_insert(rec.clone());
                ui.horizontal(|ui| {
                    let l = ui.label(format!("{} version", kind.name()));
                    ComboBox::from_id_salt(("loader", kind as u8)).selected_text(cur.as_str()).width(200.0).height(260.0).show_ui(ui, |ui| for x in v {
                        let t = if x.version == rec { format!("{} (recommended)", x.version) } else if x.stable { x.version.clone() } else { format!("{} (test version)", x.version) };
                        ui.selectable_value(cur, x.version.clone(), t);
                    }).response.labelled_by(l.id);
                });
                true
            }
            Some(Load::Failed(e)) => { let t = format!("The {} versions could not be loaded. {e}", kind.name()); notice(ui, &pal, Icon::Warning, pal.warn, &t); if ui.button("Try again").clicked() { self.loaders.remove(&key); } false }
            _ => { ui.horizontal(|ui| { ui.spinner(); ui.label(format!("Looking for {} versions", kind.name())); }); false }
        }
    }

    fn plan_body(&mut self, ui: &mut Ui, d: &mut PlanDraft) -> After {
        let pal = self.pal;
        let Some(p) = self.profile(d.profile).cloned() else { return After::Close };
        heading(ui, "Review changes");
        ui.label(muted(&pal, format!("{} · Minecraft {} · {} · from {}", p.name, p.game_version, p.loader.label(), d.from.name())));
        ui.add_space(4.0);
        let (mut ok, mut rerun, mut label) = (false, false, "Install".to_owned());
        match &d.plan {
            Load::Failed(e) => { notice(ui, &pal, Icon::Warning, pal.bad, &format!("{e}. {}", e.hint())); if ui.button("Try again").clicked() { rerun = true; } }
            Load::Ready(plan) => {
                for x in &plan.problems { notice(ui, &pal, Icon::Warning, pal.bad, x); }
                if !plan.attention.is_empty() {
                    subheading(ui, "Needs attention, will not be installed");
                    for (t, w) in &plan.attention { let via = d.batch.iter().find(|x| &x.choice.title == t).map(|x| format!(" (from {})", x.via)).unwrap_or_default(); ui.add(egui::Label::new(RichText::new(format!("{t}{via}: {w}")).color(pal.warn)).wrap()); }
                }
                if !plan.install.is_empty() { subheading(ui, "Will be installed"); }
                for i in &plan.install {
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(RichText::new(&i.project.title).font(theme::strong(15.0)));
                            let why = match &i.reason { Reason::Requested => match &i.replaces { Some((_, old)) => format!("Replaces {old}. The old file is kept in the profile's backups."), None => match d.batch.iter().find(|x| x.choice.project.as_ref() == Some(&i.project.id)) { Some(x) => format!("Selected in {}", x.via), None => "Chosen by you".into() } }, Reason::RequiredBy(w) => format!("Required by {w}"), Reason::OptionalFor(w) => format!("Optional for {w}") };
                            ui.add(egui::Label::new(muted(&pal, &i.file.filename)).wrap());
                            let lic = if i.project.license.id.is_empty() { String::new() } else { format!(" · Licence {}", i.project.license.id.trim_start_matches("LicenseRef-")) };
                            ui.add(egui::Label::new(muted(&pal, format!("{} · {}{lic}", i.version.version_number, size(i.file.size)))).wrap());
                            ui.label(muted(&pal, why));
                            if i.version.version_type != "release" { ui.label(RichText::new(format!("This is a {} version", i.version.version_type)).color(pal.warn)); }
                        });
                    });
                }
                if !plan.enable.is_empty() { subheading(ui, "Will be switched on"); for (_, t) in &plan.enable { ui.label(t); } }
                if !plan.disable.is_empty() { subheading(ui, "Will be switched off"); for (_, t) in &plan.disable { ui.label(t); } }
                if !plan.satisfied.is_empty() { subheading(ui, "Already installed"); ui.label(muted(&pal, plan.satisfied.join(", "))); }
                let mut opts: Vec<(String, String, String)> = plan.optional.iter().map(|(o, by)| (o.id.clone(), o.title.clone(), by.clone())).collect();
                for e in &d.extra { if let Some(i) = plan.install.iter().find(|i| &i.project.id == e) { opts.push((e.clone(), i.project.title.clone(), String::new())); } }
                if !opts.is_empty() {
                    subheading(ui, "Optional extras");
                    ui.label(muted(&pal, "Suggested by the authors, not needed. Tick what you want."));
                    for (id, t, by) in opts {
                        let mut on = d.extra.contains(&id);
                        if ui.checkbox(&mut on, if by.is_empty() { t } else { format!("{t} (suggested by {by})") }).changed() { if on { d.extra.push(id) } else { d.extra.retain(|x| x != &id) } rerun = true; }
                    }
                }
                ok = plan.problems.is_empty() && !(plan.install.is_empty() && plan.enable.is_empty());
                if plan.problems.is_empty() && !ok { ui.add_space(6.0); ui.label(if d.batch.is_empty() { "Nothing has to be changed. You already have this version." } else { "Nothing is left to install." }); }
                if ok { label = format!("Install ({})", size(plan.download_size())); }
                if ok { ui.add_space(4.0); ui.add(egui::Label::new(muted(&pal, "A restore point is made first. If the game does not start afterwards, you can go back with one click.")).wrap()); }
                if ok && self.running.contains_key(&p.id) { notice(ui, &pal, Icon::Warning, pal.warn, "Minecraft is running. The files are downloaded and checked now, and added after it closes."); label = format!("Download for restart ({})", size(plan.download_size())); }
            }
            _ => { ui.horizontal(|ui| { ui.spinner(); ui.label(if d.batch.is_empty() { "Checking versions and dependencies".into() } else { format!("Checking {} selected items and what they need", d.batch.len()) }); }); }
        }
        if rerun { self.run_plan(d); }
        let r = buttons(ui, &pal, &label, ok, false);
        if r == Some(true) { if let Load::Ready(plan) = &d.plan { self.be.install_plan(p, plan.clone(), d.batch.iter().map(|x| x.key.clone()).collect(), self.threads()); self.details.updates = None; if !d.batch.is_empty() { self.screen = Screen::Downloads; } } return After::Close; }
        if r == Some(false) { After::Close } else { After::Keep }
    }
}

fn version_label(v: &northstar_core::mojang::VersionRef) -> String { if v.kind == VersionKind::Snapshot { format!("{} (snapshot)", v.id) } else { v.id.clone() } }

pub fn memory_slider(ui: &mut Ui, p: &theme::Palette, mb: &mut u32) -> egui::Response {
    let total = northstar_core::sys::total_memory_mb();
    let max = northstar_core::settings::max_memory_mb(total);
    let l = ui.label("Memory limit");
    let r = ui.add(egui::Slider::new(mb, northstar_core::settings::MIN_MEMORY_MB..=max).step_by(256.0).custom_formatter(|v, _| format!("{:.2} GB", v / 1024.0)).custom_parser(|s| { let n: f64 = s.trim().trim_end_matches(|c: char| !c.is_ascii_digit()).trim().parse().ok()?; Some(if n <= 64.0 { n * 1024.0 } else { n }) })).labelled_by(l.id);
    ui.label(muted(p, format!("The most memory Minecraft may use for its own data. 2 to 4 GB suits most profiles, large mod packs may need 6 or more. Too much can cause stutter. Your computer has {:.0} GB.", total as f32 / 1024.0)));
    r
}
