//! Settings in nine categories with one search across all of them. Each row says whether it belongs to
//! the launcher or is passed on to Minecraft.
use crate::backend::{open_folder, open_text};
use crate::dialogs::{Dialog, memory_slider};
use crate::widgets::*;
use crate::{App, Load, page, theme};
use egui::{Align, ComboBox, Key, Layout, RichText, TextEdit, Ui};
use northstar_core::net::Service;
use northstar_core::options::{self, AUDIO, KEYS, Known, MOUSE, Ui as Kind};
use northstar_core::settings::{AfterLaunch, Contrast, Motion, Privacy, Settings, validate_jvm_args};
use northstar_core::{crash, updates};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Category { Game, Controls, Interface, Audio, Accounts, Privacy, Storage, Updates, Diagnostics }
const ALL: [(Category, &str); 9] = [(Category::Game, "Game"), (Category::Controls, "Controls"), (Category::Interface, "Interface"), (Category::Audio, "Audio"), (Category::Accounts, "Accounts"), (Category::Privacy, "Privacy"), (Category::Storage, "Storage"), (Category::Updates, "Updates"), (Category::Diagnostics, "Diagnostics")];

pub struct View { pub category: Category, pub search: String, /// Option name of the key bind that waits for a key.
    pub capturing: Option<String>, client_id: Option<String>,
}
impl Default for View { fn default() -> Self { View { category: Category::Game, search: String::new(), capturing: None, client_id: None } } }

pub fn show_value(k: &Known, v: &str) -> String {
    match &k.ui {
        Kind::Bool => if v == "true" { "On".into() } else { "Off".into() },
        Kind::Choice(c) => c.iter().find(|x| x.0 == v).map(|x| x.1.to_owned()).unwrap_or(v.into()),
        Kind::Percent => v.parse::<f64>().map(|f| format!("{:.0}%", f * 100.0)).unwrap_or(v.into()),
        Kind::Int(_, _, unit) => if k.key == "maxFps" && v == "260" { "Unlimited".into() } else { format!("{v} {unit}").trim_end().to_owned() },
        Kind::Float(..) => v.into(),
    }
}

impl App {
    fn find(&self, words: &[&str]) -> bool { let q = self.settings_view.search.trim().to_lowercase(); q.is_empty() || words.iter().any(|w| w.to_lowercase().contains(&q)) }

    pub(crate) fn settings_page(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        ui.horizontal(|ui| {
            heading(ui, "Settings");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let focus = self.wants_focus();
                let r = ui.add(TextEdit::singleline(&mut self.settings_view.search).desired_width(260.0).hint_text("Search settings")).accessible_name("Search settings");
                if focus { r.request_focus(); }
                if !self.settings_view.search.is_empty() && icon_button(ui, &pal, Icon::Close, "Clear search").clicked() { self.settings_view.search.clear(); }
            });
        });
        let searching = !self.settings_view.search.trim().is_empty();
        ui.horizontal_wrapped(|ui| { ui.spacing_mut().item_spacing.x = 2.0; for (c, n) in ALL { if tab(ui, &pal, !searching && self.settings_view.category == c, n).clicked() { self.settings_view.category = c; self.settings_view.search.clear(); } } });
        ui.add_space(6.0);
        let before = self.settings.clone();
        page(ui, "settings", |ui| {
            for (c, n) in ALL {
                if !searching && self.settings_view.category != c { continue; }
                if searching && !self.matches(c) { continue; }
                if searching { subheading(ui, n); }
                ui.push_id(n, |ui| match c {
                    Category::Game => self.set_game(ui), Category::Controls => self.set_controls(ui), Category::Interface => self.set_interface(ui),
                    Category::Audio => self.set_audio(ui), Category::Privacy => self.set_privacy(ui), Category::Accounts => self.set_accounts(ui), Category::Storage => self.set_storage(ui), Category::Updates => self.set_updates(ui), Category::Diagnostics => self.set_diagnostics(ui),
                });
            }
            if searching && !ALL.iter().any(|(c, _)| self.matches(*c)) { empty(ui, &pal, "No setting found", "Try a shorter word, for example “memory” or “volume”.", None); }
        });
        // Nothing is written while a slider is still being dragged.
        if self.settings != before || ui.ctx().data(|d| d.get_temp::<bool>(egui::Id::unique("settings-dirty")).unwrap_or(false)) { self.settings_dirty(ui); }
    }
    fn settings_dirty(&mut self, ui: &Ui) {
        let dragging = ui.input(|i| i.pointer.any_down());
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("settings-dirty"), dragging));
        if dragging { ui.ctx().request_repaint(); } else { self.save_settings(); }
    }

    /// The words each category can be found by.
    fn matches(&self, c: Category) -> bool {
        let known = |l: &[Known]| l.iter().any(|k| self.find(&[k.label, k.about]));
        match c {
            Category::Game => self.find(&["Memory limit", "JVM arguments", "Window size", "Start in full screen", "Show snapshots", "After launch", "Keep other programs out of the game", "injector", "cheat", "defaults"]),
            Category::Controls => known(&MOUSE) || KEYS.iter().any(|k| self.find(&[k.1, "Key binds"])),
            Category::Interface => self.find(&["Text size", "Contrast", "Animations", "Reduced motion", "Activity bar", "Memory and processor monitor", "HUD"]),
            Category::Audio => known(&AUDIO),
            Category::Privacy => self.find(&["Modrinth catalogue", "OneClient curated list", "Project images", "Automatic mod update checks", "Launcher update checks", "Launcher access requests", "Player badge", "Analytics", "Crash uploads", "Presence", "telemetry", "optional services"]),
            Category::Accounts => self.find(&["Microsoft account", "Sign in", "Sign out", "Client ID", "Launcher access", "Email address"]),
            Category::Storage => self.find(&["Parallel downloads", "Data folder", "Storage", "Cache", "Clear cache", "Backups", "Restore"]),
            Category::Updates => self.find(&["Launcher updates", "Version"]),
            Category::Diagnostics => self.find(&["Launcher log", "Java", "Diagnostics", "Reset all settings"]),
        }
    }
    fn scope(&self, ui: &mut Ui, game: bool, text: &str) { ui.horizontal_wrapped(|ui| { badge(ui, if game { "Passed into Minecraft" } else { "Launcher only" }, if game { self.pal.ice } else { self.pal.muted }); ui.label(muted(&self.pal, text)); }); ui.add_space(8.0); }

    fn set_game(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        self.scope(ui, true, "Used for profiles you create from now on. Existing profiles have their own values in their Settings tab.");
        if self.find(&["Memory limit", "defaults"]) { memory_slider(ui, &pal, &mut self.settings.memory_mb); ui.add_space(10.0); }
        if self.find(&["JVM arguments", "defaults"]) {
            row(ui, &pal, "JVM arguments", "Optional, for experts. Empty means the arguments Mojang recommends for each version.", |ui| {
                if ui.add_enabled(!self.settings.jvm_args.is_empty(), egui::Button::new("Reset")).clicked() { self.settings.jvm_args.clear(); }
                // Kept separately while it is invalid, so a typo is neither saved nor lost.
                let id = ui.scope_id().with("jvm");
                let mut t = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| self.settings.jvm_args.clone());
                if ui.add(TextEdit::singleline(&mut t).desired_width(260.0).font(egui::TextStyle::Monospace).align(egui::Align2::LEFT_CENTER).hint_text("Recommended")).accessible_name("JVM arguments").changed() {
                    if validate_jvm_args(&t).is_ok() { self.settings.jvm_args = t.clone(); ui.data_mut(|d| d.remove::<String>(id)); } else { ui.data_mut(|d| d.insert_temp(id, t.clone())); }
                }
                if let Err(e) = validate_jvm_args(&t) { ui.label(RichText::new(e.to_string()).color(pal.bad)); }
            });
        }
        if self.find(&["Start in full screen"]) { row(ui, &pal, "Start in full screen", "", |ui| switch(ui, &pal, &mut self.settings.fullscreen, "Start in full screen")); }
        if self.find(&["Window size"]) { let w = &mut self.settings.window; row(ui, &pal, "Window size", "Width and height in pixels.", |ui| { ui.add(egui::DragValue::new(&mut w.1).range(480..=4320)).accessible_name("Window height"); ui.label("by"); ui.add(egui::DragValue::new(&mut w.0).range(640..=7680)).accessible_name("Window width"); }); }
        ui.add_space(8.0);
        self.scope(ui, false, "How NorthstarClient behaves around the game.");
        if self.find(&["Show snapshots"]) { row(ui, &pal, "Show snapshots", "List unfinished test versions next to releases.", |ui| switch(ui, &pal, &mut self.settings.show_snapshots, "Show snapshots")); }
        if self.find(&["Keep other programs out of the game", "injector", "cheat"]) { row(ui, &pal, "Keep other programs out of the game", "Closes the game process to other programs, so that injectors such as the one of Prestige Client can't put code into it. Programs that draw over or record the game from the inside, such as some overlays and OBS game capture, may stop working with it. Programs that run as administrator can get around it.", |ui| switch(ui, &pal, &mut self.settings.keep_out, "Keep other programs out of the game")); }
        if self.find(&["After launch"]) { row(ui, &pal, "After launch", "What NorthstarClient does when Minecraft has started.", |ui| { let v = &mut self.settings.after_launch; ComboBox::from_id_salt("after").selected_text(if *v == AfterLaunch::KeepOpen { "Stay open" } else { "Minimize" }).show_ui(ui, |ui| { ui.selectable_value(v, AfterLaunch::KeepOpen, "Stay open"); ui.selectable_value(v, AfterLaunch::Minimize, "Minimize"); }).response.accessible_name("After launch"); }); }
    }

    /// Choose whose options are edited. Returns the profile, or explains why there is none.
    fn options_for(&mut self, ui: &mut Ui) -> Option<northstar_core::profile::Profile> {
        let Some(p) = self.selected().cloned() else { ui.label("These settings belong to a profile. Create one first."); return None };
        self.scope(ui, true, "Stored in the options file of one profile.");
        ui.horizontal(|ui| {
            let l = ui.label("Settings for");
            ComboBox::from_id_salt("options-for").selected_text(&p.name).width(260.0).show_ui(ui, |ui| for q in self.profiles.clone() { if ui.selectable_label(q.id == p.id, format!("{} ({})", q.name, q.game_version)).clicked() { self.select(q.id); } }).response.labelled_by(l.id);
        });
        self.options_state(ui, &p);
        ui.add_space(6.0);
        Some(p)
    }
    pub(crate) fn options_state(&self, ui: &mut Ui, p: &northstar_core::profile::Profile) {
        let pal = self.pal;
        if self.running.contains_key(&p.id) { notice(ui, &pal, Icon::Warning, pal.warn, "Minecraft is running and would overwrite changes made here. Close it first, or change the setting in the game."); } else if !options::exists(&self.be.paths, p) { ui.label(muted(&pal, "This profile has not been started yet. Your choices are saved and handed to Minecraft at the first start.")); }
    }
    pub(crate) fn change_options(&mut self, mut p: northstar_core::profile::Profile, e: &[(String, Option<String>)]) { let r = options::change(&self.be.paths, &mut p, e); if self.report(r).is_some() { if let Some(x) = self.profiles.iter_mut().find(|x| x.id == p.id) { *x = p; } } }

    pub(crate) fn known_rows(&mut self, ui: &mut Ui, p: &northstar_core::profile::Profile, list: &[Known]) {
        let pal = self.pal;
        let o = options::load(&self.be.paths, p);
        let mut edit = None;
        ui.add_enabled_ui(!self.running.contains_key(&p.id), |ui| for k in list.iter().filter(|k| self.find(&[k.label, k.about])) {
            let cur = o.get(k.key).map(str::to_owned);
            let v = cur.clone().unwrap_or(k.default.into());
            row(ui, &pal, k.label, k.about, |ui| {
                if icon_button_if(ui, &pal, cur.is_some(), Icon::Refresh, &format!("Reset {} to Minecraft's default", k.label)).clicked() { edit = Some((k.key.to_owned(), None)); }
                // While dragging, the new number lives here; it is written once on release.
                let id = ui.scope_id().with(("option", p.id, k.key));
                let slide = |ui: &mut Ui, mut n: f64, lo: f64, hi: f64, step: f64, f: &dyn Fn(f64) -> String| {
                    n = ui.data(|d| d.get_temp(id)).unwrap_or(n);
                    let r = ui.add(egui::Slider::new(&mut n, lo..=hi).step_by(step).custom_formatter(|v, _| f(v))).accessible_name(k.label);
                    if r.changed() { ui.data_mut(|d| d.insert_temp(id, n)); }
                    if !r.dragged() && !r.has_focus() || r.drag_stopped() || r.lost_focus() { if let Some(n) = ui.data_mut(|d| d.remove_temp::<f64>(id)) { return Some(n); } }
                    None
                };
                match &k.ui {
                    Kind::Bool => { let mut b = v == "true"; if switch(ui, &pal, &mut b, k.label).changed() { edit = Some((k.key.into(), Some(b.to_string()))); } }
                    Kind::Choice(c) => { let mut s = v.clone(); ComboBox::from_id_salt(k.key).selected_text(show_value(k, &v)).show_ui(ui, |ui| for (a, b) in *c { ui.selectable_value(&mut s, a.to_string(), *b); }).response.accessible_name(k.label); if s != v { edit = Some((k.key.into(), Some(s))); } }
                    Kind::Int(lo, hi, _) => if let Some(n) = slide(ui, v.parse().unwrap_or(*lo as f64), *lo as f64, *hi as f64, if k.key == "maxFps" { 10.0 } else { 1.0 }, &|x| show_value(k, &format!("{x:.0}"))) { edit = Some((k.key.into(), Some(format!("{n:.0}")))); },
                    Kind::Float(lo, hi) => if let Some(n) = slide(ui, v.parse().unwrap_or(*lo), *lo, *hi, 0.05, &|x| format!("{x:.2}")) { edit = Some((k.key.into(), Some(format!("{:?}", (n * 100.0).round() / 100.0)))); },
                    Kind::Percent => if let Some(n) = slide(ui, v.parse().unwrap_or(1.0), 0.0, 1.0, 0.01, &|x| format!("{:.0}%", x * 100.0)) { edit = Some((k.key.into(), Some(format!("{:?}", (n * 100.0).round() / 100.0)))); },
                }
            });
        });
        if let Some(e) = edit { self.change_options(p.clone(), &[e]); }
    }

    fn set_controls(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let Some(p) = self.options_for(ui) else { return };
        self.known_rows(ui, &p, &MOUSE);
        if !options::keys_supported(&p) { ui.label("Minecraft versions before 1.13 store key binds as numbers. Change them in the game instead."); return; }
        let o = options::load(&self.be.paths, &p);
        let clashes = options::key_conflicts(&o);
        ui.horizontal(|ui| {
            subheading(ui, "Key binds");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| if ui.button("Reset all key binds").clicked() { let e: Vec<_> = KEYS.iter().map(|k| (format!("key_{}", k.0), None)).collect(); self.change_options(p.clone(), &e); });
        });
        let mut edit = None;
        // A pressed key goes to the waiting bind. Escape keeps the old one, Delete clears it.
        if let Some(name) = self.settings_view.capturing.clone() {
            match captured(ui) { Some(Got::Cancel) => self.settings_view.capturing = None, Some(Got::Key(k)) => { edit = Some((name, Some(k))); self.settings_view.capturing = None; } None => {} }
        }
        let mut group = "";
        for (k, label, default, g) in KEYS.iter().filter(|k| self.find(&[k.1, "Key binds"])).collect::<Vec<_>>() {
            if *g != group { group = g; subheading(ui, g); }
            let opt = format!("key_{k}");
            let cur = o.get(&opt).unwrap_or(default).to_owned();
            let others: Vec<_> = clashes.get(&cur).map(|v| v.iter().filter(|x| x != label).cloned().collect()).unwrap_or_default();
            let about = if others.is_empty() { String::new() } else { format!("Also used for: {}", others.join(", ")) };
            row(ui, &pal, label, &about, |ui| {
                if icon_button_if(ui, &pal, cur != *default, Icon::Refresh, &format!("Reset {label} to {}", options::pretty_key(default))).clicked() { edit = Some((opt.clone(), None)); }
                let waiting = self.settings_view.capturing.as_ref() == Some(&opt);
                let t = if waiting { "Press a key".to_owned() } else { options::pretty_key(&cur) };
                let b = ui.add_enabled(!self.running.contains_key(&p.id), egui::Button::new(RichText::new(t).color(if waiting { pal.star } else if others.is_empty() { pal.text } else { pal.warn })).min_size(egui::vec2(150.0, 32.0)).selected(waiting)).accessible_name(format!("{label}: {}", options::pretty_key(&cur)));
                if b.clicked() && !waiting { self.settings_view.capturing = Some(opt.clone()); b.surrender_focus(); }
            });
        }
        if self.settings_view.capturing.is_some() { ui.label(muted(&pal, "Press the new key or mouse button. Escape keeps the old one, Delete removes the bind.")); ui.ctx().request_repaint(); }
        if let Some(e) = edit { self.change_options(p, &[e]); }
    }

    fn set_interface(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        self.scope(ui, false, "Appearance of NorthstarClient itself.");
        let s = &mut self.settings;
        let q = self.settings_view.search.trim().to_lowercase();
        let hit = |w: &[&str]| q.is_empty() || w.iter().any(|w| w.to_lowercase().contains(&q));
        if hit(&["Text size"]) { row(ui, &pal, "Text size", "Scales the whole window.", |ui| { let mut v = (s.text_scale * 100.0).round() as u32; let old = v; ComboBox::from_id_salt("scale").selected_text(format!("{v}%")).show_ui(ui, |ui| for n in [85, 100, 115, 130, 145, 160] { ui.selectable_value(&mut v, n, format!("{n}%")); }).response.accessible_name("Text size"); if v != old { s.text_scale = v as f32 / 100.0; } }); }
        if hit(&["Contrast"]) { row(ui, &pal, "Contrast", "Follows the contrast themes of Windows unless you choose otherwise.", |ui| { let n = |c| match c { Contrast::System => "Same as Windows", Contrast::Standard => "Standard", Contrast::High => "High contrast" }; ComboBox::from_id_salt("contrast").selected_text(n(s.contrast)).show_ui(ui, |ui| for c in [Contrast::System, Contrast::Standard, Contrast::High] { ui.selectable_value(&mut s.contrast, c, n(c)); }).response.accessible_name("Contrast"); }); }
        if hit(&["Animations", "Reduced motion"]) { row(ui, &pal, "Animations", "NorthstarClient uses few animations. Reduced motion turns them off.", |ui| { let n = |c| match c { Motion::System => "Same as Windows", Motion::Full => "On", Motion::Reduced => "Reduced motion" }; ComboBox::from_id_salt("motion").selected_text(n(s.motion)).show_ui(ui, |ui| for c in [Motion::System, Motion::Full, Motion::Reduced] { ui.selectable_value(&mut s.motion, c, n(c)); }).response.accessible_name("Animations"); }); }
        if hit(&["Activity bar"]) { row(ui, &pal, "Activity bar", "Shows the current download at the bottom of every page.", |ui| switch(ui, &pal, &mut s.show_activity, "Activity bar")); }
        if hit(&["Memory and processor monitor", "HUD"]) {
            row(ui, &pal, "Memory and processor monitor", "Shows what Minecraft uses while it runs, on the profile page. Measured by Windows from outside the game.", |ui| switch(ui, &pal, &mut s.show_monitor, "Memory and processor monitor"));
            ui.label(muted(&pal, "Apart from the menu background and its buttons, the practice times, two switches in Minecraft's Video Settings and the in-game mod screen, NorthstarClient draws nothing inside the game. For frames per second, press F3 in Minecraft, or add a display mod to the profile from Discover."));
        }
    }

    fn set_audio(&mut self, ui: &mut Ui) { if let Some(p) = self.options_for(ui) { self.known_rows(ui, &p, &AUDIO); } }

    /// One optional service: what it is for, whom it contacts and what it sends.
    fn service_row(ui: &mut Ui, pal: &theme::Palette, name: &str, about: &str, to: &[Service], sent: &str, on: &mut bool) {
        let hosts: Vec<&str> = to.iter().flat_map(|s| s.hosts().iter().copied()).collect();
        row(ui, pal, name, &format!("{about}\nContacts: {}.\nSends: {sent}", if hosts.is_empty() { "nothing in this build".to_owned() } else { hosts.join(", ") }), |ui| switch(ui, pal, on, name));
    }
    fn set_privacy(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        self.scope(ui, false, "What NorthstarClient contacts, and why.");
        ui.horizontal_wrapped(|ui| {
            if ui.button("Disable all optional services").clicked() { (self.settings.privacy, self.settings.badge_asked) = (Privacy::all_off(), true); }
            ui.label(muted(&pal, "Installed profiles stay playable."));
        });
        subheading(ui, "Optional");
        ui.label(muted(&pal, "Like any website, each of these also sees your IP address."));
        let access = self.be.http.access().and_then(|u| u.host_str().map(str::to_owned));
        let badges = self.be.http.badges().and_then(|u| u.host_str().map(str::to_owned));
        let discord = self.be.http.discord().is_some();
        let s = &mut self.settings.privacy;
        Self::service_row(ui, &pal, "Modrinth catalogue", "Search, installs and updates from Modrinth.", &[Service::Modrinth], "your search words, the Minecraft version and loader, and the projects you open.", &mut s.modrinth);
        ui.add_enabled_ui(s.modrinth, |ui| {
            Self::service_row(ui, &pal, "Project images", "Icons in Discover.", &[Service::ModrinthImages], "the address of each image.", &mut s.images);
            Self::service_row(ui, &pal, "Automatic mod update checks", "Looks for updates when you open a mod list. Off means only when you press the button.", &[Service::Modrinth], "checksums of mods that came from Modrinth. Not your files.", &mut s.auto_mod_updates);
        });
        Self::service_row(ui, &pal, "OneClient curated list", "Reads the public list when you open it in Discover.", &[Service::CuratedList], "nothing about you. It downloads public files from GitHub.", &mut s.curated);
        let on = updates::configured(&self.be.http);
        ui.add_enabled_ui(on, |ui| { let mut v = s.update_checks && on; let old = v; Self::service_row(ui, &pal, "Launcher update checks", if on { "Asks the NorthstarClient project for a newer version at start-up." } else { "Not available: this build has no release channel." }, if on { &[Service::LauncherUpdates] } else { &[] }, if on { "nothing about you. As with every website, the servers see your internet address." } else { "nothing." }, &mut v); if v != old { (s.update_checks, self.settings.update_asked) = (v, true); } });
        ui.add_enabled_ui(access.is_some(), |ui| {
            let mut v = s.access && access.is_some();
            let about = match &access { Some(h) => format!("Asks the project for access with your email address, only when you press a button in Accounts.\nContacts: {h}.\nSends: the address and the code you enter. Never your Microsoft or Minecraft account."), None => "Not available: this build has no access service.\nContacts: nothing in this build.\nSends: nothing.".into() };
            row(ui, &pal, "Launcher access requests", &about, |ui| if switch(ui, &pal, &mut v, "Launcher access requests").clicked() { s.access = v; });
        });
        if let Some(h) = &badges {
            let mut v = s.badges;
            let about = format!("A small path of stars next to your name that other NorthstarClient players see on servers, and you see theirs. Works with Fabric on Minecraft 26.4, 26.3 and 1.21.11, from the next start of the game.\nContacts: {h}, a list on Google's Firebase.\nSends: your player ID and a proof from Minecraft that it is yours, every few minutes while you are on a server, and the player IDs of people whose names you see. Not which server, and no account token. Anyone who knows your player ID could find out that you are playing. Your entry is removed when you leave, and can't be read any more after 20 minutes at the latest.");
            row(ui, &pal, "Player badge", &about, |ui| if switch(ui, &pal, &mut v, "Player badge").clicked() { (s.badges, self.settings.badge_asked) = (v, true); });
        } else {
            // Once there is a list, whoever left this on is told about it first.
            let mut v = s.badges;
            row(ui, &pal, "Player badge", "A small path of stars next to your own name, in the player list and above your head in third person. Only you see it so far. Works with Fabric on Minecraft 26.4, 26.3 and 1.21.11, from the next start of the game.\nContacts: nothing in this build.\nSends: nothing.", |ui| if switch(ui, &pal, &mut v, "Player badge").clicked() { (s.badges, self.settings.badge_asked) = (v, !v); });
        }
        if discord {
            let mut v = s.discord;
            row(ui, &pal, "Discord status", "Shows \"Playing NorthstarClient\" in your Discord profile while a game runs that you started here, with a button to the project's website. Whoever can see your Discord activity sees it. It ends with the game, or when you close this launcher.\nContacts: only the Discord app on this computer, which passes it on.\nSends: the Minecraft version, the loader and when you started. Not your profile's name, your world, your server or your account.", |ui| if switch(ui, &pal, &mut v, "Discord status").clicked() { s.discord = v; });
        }
        subheading(ui, "Needed for playing");
        ui.label(muted(&pal, "Contacted only when you install, sign in or play."));
        for (sv, a) in [(Service::Mojang, "Version list, game files and Java."), (Service::Loaders, "Loader versions and files, only for profiles that use one."), (Service::Microsoft, "Microsoft, Xbox Live and Minecraft services. They confirm that you own the game.")] { row(ui, &pal, sv.name(), &format!("{a}\nContacts: {}.", sv.hosts().join(", ")), |_| {}); }
        subheading(ui, "On this computer only");
        row(ui, &pal, "In-game mod screen and menu background", "Switched per profile in its Settings tab. The game and this launcher talk through a private Windows channel that only your Windows account and the game NorthstarClient started can use. No network port is opened, and multiplayer servers can't reach it. The game says which world or server you are on, so that a restart can go back there. For \"Jump back in\", each profile's folder keeps when you last joined its last 30 servers. Nothing of this is sent anywhere. Searches made in the game go through this launcher and follow the switches above.\nContacts: nothing by itself.", |_| {});
        subheading(ui, "Not part of NorthstarClient");
        ui.add(egui::Label::new(format!("There are no analytics, crash uploads or telemetry in this version{}. Profiles, mod lists, settings and logs stay on your computer unless you copy and share them yourself. Minecraft and the mods you install have their own network features, which NorthstarClient does not control.", match (badges.is_some(), discord) { (true, true) => ", and nobody is told that you are playing, except through the Discord status and the player badge while they are on", (true, false) => ", and nobody is told that you are playing, except through the player badge while it is on", (false, true) => ", and nobody is told that you are playing, except through the Discord status while it is on", _ => ", and nobody is told that you are playing" })).wrap());
    }

    fn set_accounts(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        self.scope(ui, false, "The selected account is used for every profile.");
        for a in self.accounts.list.clone() {
            let on = self.accounts.selected.as_ref() == Some(&a.uuid);
            card(&pal).show(ui, |ui| { ui.set_width(ui.available_width()); ui.horizontal(|ui| {
                ui.vertical(|ui| { ui.label(RichText::new(&a.name).font(theme::strong(16.0))); ui.label(muted(&pal, format!("Ownership confirmed {}", ago(a.last_verified)))); });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Remove").accessible_name(format!("Remove {}", a.name)).clicked() { self.dialog = Some(Dialog::RemoveAccount(a.uuid.clone())); }
                    if on { badge(ui, "Selected", pal.good); } else if ui.button("Use this account").clicked() { self.accounts.selected = Some(a.uuid.clone()); let r = self.accounts.save(&self.be.paths); self.report(r); }
                });
            }); });
        }
        let ready = northstar_core::account::check_client_id(&self.settings.client_id()).is_ok();
        let busy = self.sign_in_job.is_some();
        ui.add_space(6.0);
        if let Some((c, until)) = self.code.clone() {
            card(&pal).show(ui, |ui| {
                ui.set_width(ui.available_width());
                subheading(ui, "Enter this code on Microsoft's page");
                ui.label(RichText::new(&c.user_code).font(egui::FontId::monospace(34.0)).color(pal.star));
                let left = until.saturating_duration_since(std::time::Instant::now()).as_secs();
                ui.label(muted(&pal, format!("{} · valid for another {}", c.verification_uri, span(left))));
                ui.label("Only enter it if you started this sign-in yourself.");
                ui.horizontal(|ui| {
                    if primary(ui, &pal, "Copy code and open page").clicked() { ui.ctx().copy_text(c.user_code.clone()); ui.ctx().open_url(egui::OpenUrl::new_tab(&c.verification_uri)); }
                    if ui.button("Cancel").clicked() { if let Some(j) = self.sign_in_job { self.be.jobs.cancel(j); } }
                });
            });
            ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
        } else if busy {
            ui.horizontal(|ui| { ui.spinner(); ui.label("Contacting Microsoft"); if ui.button("Cancel").clicked() { if let Some(j) = self.sign_in_job { self.be.jobs.cancel(j); } } });
        } else {
            if self.accounts.list.is_empty() { ui.label("You sign in on Microsoft's website with a short code. NorthstarClient never sees your password. The sign-in is stored in Windows Credential Manager."); ui.add_space(4.0); }
            if primary_if(ui, &pal, ready, if self.accounts.list.is_empty() { "Sign in with Microsoft" } else { "Add another account" }).on_disabled_hover_text("The client ID below is not complete").clicked() { self.start_sign_in(); }
        }
        if let Some(e) = &self.sign_in_error { let t = e.to_string(); ui.add_space(4.0); notice(ui, &pal, Icon::Warning, pal.bad, &t); }

        subheading(ui, "Your own app registration");
        ui.add(egui::Label::new(muted(&pal, "Leave this empty unless you build your own version of the launcher. NorthstarClient has its own registration at Microsoft. A different one must allow personal Microsoft accounts and public client flows, and Mojang has to approve it.")).wrap());
        ui.horizontal_wrapped(|ui| { ui.hyperlink_to("Register an app", "https://entra.microsoft.com/#view/Microsoft_AAD_RegisteredApps/ApplicationsListBlade"); ui.hyperlink_to("Mojang review form", "https://aka.ms/mce-reviewappid"); });
        let mut t = self.settings_view.client_id.clone().unwrap_or_else(|| self.settings.msa_client_id.clone());
        row(ui, &pal, "Application (client) ID", "Looks like 00000000-0000-0000-0000-000000000000.", |ui| {
            let good = t.trim().is_empty() || northstar_core::account::check_client_id(&t).is_ok();
            let changed = t.trim() != self.settings.msa_client_id;
            if ui.add_enabled(good && changed && !busy, egui::Button::new("Save")).clicked() { self.settings.msa_client_id = northstar_core::account::check_client_id(&t).unwrap_or_default(); self.settings_view.client_id = None; self.sign_in_error = None; return; }
            if ui.add(TextEdit::singleline(&mut t).desired_width(300.0).font(egui::TextStyle::Monospace).align(egui::Align2::LEFT_CENTER).char_limit(64)).accessible_name("Application (client) ID").changed() { self.settings_view.client_id = Some(t.clone()); }
        });
        if northstar_core::account::check_client_id(&t).is_err() && !t.trim().is_empty() { ui.label(RichText::new("That is not a complete client ID yet.").color(pal.bad)); }
        ui.add_space(10.0);
        self.access_section(ui);
    }

    fn set_storage(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        self.scope(ui, false, "Downloads, disk space and backups.");
        let paths = self.be.paths.clone();
        if self.find(&["Parallel downloads", "Storage"]) { row(ui, &pal, "Parallel downloads", "Lower this if downloads disturb other programs on your network.", |ui| ui.add(egui::Slider::new(&mut self.settings.parallel_downloads, 1..=16)).accessible_name("Parallel downloads")); }
        if self.find(&["Data folder", "Storage"]) { row(ui, &pal, "Data folder", &paths.root.display().to_string(), |ui| if ui.button("Open").accessible_name("Open data folder").clicked() { open_folder(&paths.root); }); }
        if self.find(&["Cache", "Clear cache", "Storage"]) {
            if self.usage.is_none() { self.usage = Some(Default::default()); self.be.load_usage(); }
            let u = self.usage.unwrap_or_default();
            row(ui, &pal, "Cache", "Version list, curated list and project images. They are fetched again when needed. Profiles, mods, worlds and game files are not part of it.", |ui| { if ui.add_enabled(u.cache > 0, egui::Button::new("Clear cache")).clicked() { self.discover.curated = None; self.images.clear(); self.be.clear_cache(); } ui.label(size(u.cache)); });
            for (n, a, v) in [("Game files", "Shared by all profiles, so each version is stored only once.", u.game_files), ("Java", "Versions that NorthstarClient installed from Mojang.", u.java), ("Profiles", "Mods, worlds, settings and older copies of changed files.", u.profiles), ("Backups", "Files made with “Back up”.", u.backups)] { row(ui, &pal, n, a, |ui| ui.label(size(v))); }
        }
        if self.find(&["Backups", "Restore"]) {
            ui.horizontal(|ui| { subheading(ui, "Backups"); ui.with_layout(Layout::right_to_left(Align::Center), |ui| if ui.button("Restore from a file").clicked() { self.be.pick(crate::backend::Pick::Backup, String::new()); }); });
            if self.backups.is_none() { self.backups = Some(vec![]); self.be.load_backups(); }
            let list = self.backups.clone().unwrap_or_default();
            if list.is_empty() { ui.label(muted(&pal, "No backups yet. Open the menu of a profile and choose “Back up”.")); }
            for b in list {
                row(ui, &pal, &b.info.name, &format!("Minecraft {} · {} · {} · {}{}", b.info.game_version, b.info.loader, ago(b.info.created), size(b.size), if b.info.worlds { " · with worlds" } else { "" }), |ui| {
                    if ui.button("Delete").accessible_name(format!("Delete backup of {}", b.info.name)).clicked() { self.dialog = Some(Dialog::DeleteBackup(Box::new(b.clone()))); }
                    if ui.button("Restore").accessible_name(format!("Restore {}", b.info.name)).clicked() { self.offer_restore(b.file.clone()); }
                });
            }
        }
    }

    fn set_diagnostics(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        self.scope(ui, false, "For finding problems. Nothing here is sent anywhere.");
        let paths = self.be.paths.clone();
        if self.find(&["Launcher log", "Diagnostics"]) {
            let log = paths.logs().join("northstar.log");
            row(ui, &pal, "Launcher log", "Contains no tokens or account details.", |ui| {
                if ui.button("Open").accessible_name("Open launcher log").clicked() { open_text(&log); }
                if ui.button("Copy diagnostics").on_hover_text("Version, system and the end of the log, with personal details removed").clicked() {
                    let (total, free) = northstar_core::sys::memory_mb();
                    let j = self.javas.iter().flatten().map(|j| j.version.clone()).collect::<Vec<_>>().join(", ");
                    let tail = crash::read_tail(&log, 16 * 1024).unwrap_or_default();
                    ui.ctx().copy_text(format!("NorthstarClient {}\nWindows {}\nMemory {free} of {total} MB free\nJava: {j}\nProfiles: {}\n\n{tail}", northstar_core::VERSION, northstar_core::sys::os_version(), self.profiles.len()));
                    self.toast(true, "Copied without personal details");
                }
            });
        }
        if self.find(&["Java", "Diagnostics"]) {
            subheading(ui, "Java on this computer");
            match self.javas.clone() {
                None => { ui.spinner(); }
                Some(v) => {
                    if v.is_empty() { ui.label("None found. NorthstarClient offers the right one when you launch a profile."); }
                    for j in v { ui.horizontal_wrapped(|ui| { ui.label(format!("Java {}", j.version)); if j.managed { badge(ui, "Managed by NorthstarClient", pal.ice); } if !j.x64 { badge(ui, "Not 64-bit", pal.warn); } ui.label(muted(&pal, j.home.display().to_string())); }); }
                    if ui.button("Search again").clicked() { self.javas = None; self.be.load_javas(); }
                }
            }
        }
        if self.find(&["Reset all settings"]) {
            ui.add_space(10.0);
            row(ui, &pal, "Reset all settings", "Back to the defaults. Profiles, accounts and the client ID are kept.", |ui| if ui.button("Reset").accessible_name("Reset all settings").clicked() { self.settings = Settings { selected_profile: self.settings.selected_profile, msa_client_id: self.settings.msa_client_id.clone(), ..Default::default() }; self.toast(true, "Settings were reset"); });
        }
        if matches!(self.manifest, Load::Ready((_, false))) { ui.label(muted(&pal, "Mojang could not be reached, so the version list may be out of date.")); }
    }

    fn set_updates(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        self.scope(ui, false, "Only releases signed by the NorthstarClient project are accepted.");
        if self.find(&["Launcher updates", "Version"]) {
            subheading(ui, "Launcher updates");
            ui.label(format!("NorthstarClient {}", northstar_core::VERSION));
            ui.label(muted(&pal, "This concerns only the launcher. Minecraft, loader and mod updates are managed in each profile."));
            if !updates::configured(&self.be.http) { ui.label("This build has no release channel, so it can't look for updates. New versions have to be installed by hand."); } else {
                if self.updated.is_some() || self.update_job().is_some() { self.update_progress(ui); return; }
                match self.release.clone() {
                    Some(Ok(Some(r))) if self.settings.deferred_update.as_ref() != Some(&r.version) => {
                        ui.label(RichText::new(format!("Version {} is available", r.version)).font(theme::strong(15.0)));
                        ui.add(egui::Label::new(&r.notes).wrap());
                        ui.horizontal(|ui| { if primary(ui, &pal, "Update now").clicked() { self.be.download_release(r.clone()); } if ui.button("Not now").clicked() { self.settings.deferred_update = Some(r.version.clone()); } });
                    }
                    Some(Ok(_)) => { ui.label("No newer version to install."); }
                    Some(Err(e)) => { ui.label(e.to_string()); }
                    None => {}
                }
                if ui.button("Check now").clicked() { self.settings.deferred_update = None; self.release = None; self.be.check_release(); }
            }
        }
    }
}

enum Got { Cancel, Key(String) }
fn captured(ui: &Ui) -> Option<Got> {
    ui.input(|i| {
        for e in &i.events {
            match e {
                egui::Event::Key { key: Key::Escape, pressed: true, .. } => return Some(Got::Cancel),
                egui::Event::Key { key: Key::Delete, pressed: true, .. } => return Some(Got::Key("key.keyboard.unknown".into())),
                egui::Event::Key { key, pressed: true, .. } => if let Some(k) = glfw_name(*key) { return Some(Got::Key(format!("key.keyboard.{k}"))); },
                egui::Event::PointerButton { button, pressed: true, .. } => return Some(Got::Key(format!("key.mouse.{}", match button { egui::PointerButton::Primary => "left", egui::PointerButton::Secondary => "right", egui::PointerButton::Middle => "middle", egui::PointerButton::Extra1 => "4", egui::PointerButton::Extra2 => "5" }))),
                _ => {}
            }
        }
        // egui reports modifiers as a state, not as keys; left and right can't be told apart.
        if i.modifiers.shift { Some(Got::Key("key.keyboard.left.shift".into())) } else if i.modifiers.ctrl { Some(Got::Key("key.keyboard.left.control".into())) } else if i.modifiers.alt { Some(Got::Key("key.keyboard.left.alt".into())) } else { None }
    })
}
/// Minecraft's name for a key, or `None` for keys it has no bind for.
fn glfw_name(k: Key) -> Option<String> {
    Some(match k {
        Key::ArrowUp => "up", Key::ArrowDown => "down", Key::ArrowLeft => "left", Key::ArrowRight => "right", Key::Tab => "tab", Key::Space => "space", Key::Enter => "enter", Key::Backspace => "backspace",
        Key::Insert => "insert", Key::Home => "home", Key::End => "end", Key::PageUp => "page.up", Key::PageDown => "page.down", Key::Minus => "minus", Key::Equals => "equal", Key::Comma => "comma", Key::Period => "period",
        Key::Slash => "slash", Key::Backslash => "backslash", Key::Semicolon => "semicolon", Key::Quote => "apostrophe", Key::OpenBracket => "left.bracket", Key::CloseBracket => "right.bracket", Key::Backtick => "grave.accent",
        k => { let n = k.name().to_ascii_lowercase(); let ok = n.len() == 1 && n.chars().all(|c| c.is_ascii_alphanumeric()) || n.strip_prefix('f').is_some_and(|d| d.parse::<u8>().is_ok_and(|d| (1..=25).contains(&d))); return ok.then_some(n); }
    }.into())
}
