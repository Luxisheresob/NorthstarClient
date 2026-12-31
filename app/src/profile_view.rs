//! Profile details: overview, mods, packs, settings, mod configs, files and logs.
use crate::backend::{Pick, open_folder, open_text, reveal};
use crate::dialogs::{Dialog, memory_slider};
use crate::library::log_box;
use crate::widgets::*;
use crate::{App, Load, Screen, Tab, page, theme};
use egui::{Align, ComboBox, Layout, RichText, Sense, TextEdit, Ui, vec2};
use northstar_core::content::{self, ContentItem, ContentKind, Fit, Provider, Source};
use northstar_core::java::{self, JavaChoice};
use northstar_core::loaders::LoaderKind;
use northstar_core::modconfig::{self, Val};
use northstar_core::modrinth::Request;
use northstar_core::mojang::VersionKind;
use northstar_core::options;
use northstar_core::profile::{self, Profile};
use northstar_core::settings::validate_jvm_args;

impl App {
    pub(crate) fn profile_view(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let Some(p) = self.details.id.and_then(|i| self.profile(i)).cloned() else { self.screen = Screen::Library; return };
        ui.horizontal(|ui| {
            if icon_button(ui, &pal, Icon::Back, "Back to library").clicked() { self.screen = Screen::Library; }
            let (r, _) = ui.allocate_exact_size(vec2(52.0, 52.0), Sense::hover());
            portrait(ui, r, p.id, &pal);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.profile_menu(ui, &p);
                self.play_controls(ui, &p, true);
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.add(egui::Label::new(RichText::new(&p.name).heading()).truncate());
                    ui.add(egui::Label::new(muted(&pal, format!("Minecraft {} · {}", p.game_version, p.loader.label()))).truncate());
                });
            });
        });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (t, n) in [(Tab::Overview, "Overview"), (Tab::Mods, "Mods"), (Tab::Packs, "Resource packs"), (Tab::Shaders, "Shaders"), (Tab::Settings, "Settings"), (Tab::Config, "Mod configs"), (Tab::Rescue, "Rescue"), (Tab::Files, "Files"), (Tab::Logs, "Logs")] {
                if tab(ui, &pal, self.tab == t, n).clicked() { self.details.search.clear(); self.open_profile(p.id, t); }
            }
        });
        ui.add_space(8.0);
        match self.tab {
            Tab::Overview => self.overview(ui, &p),
            Tab::Mods => self.content_tab(ui, &p, ContentKind::Mod),
            Tab::Packs => self.content_tab(ui, &p, ContentKind::ResourcePack),
            Tab::Shaders => self.content_tab(ui, &p, ContentKind::Shader),
            Tab::Settings => self.profile_settings(ui, &p),
            Tab::Config => self.configs(ui, &p),
            Tab::Rescue => self.rescue_tab(ui, &p),
            Tab::Files => self.files(ui, &p),
            Tab::Logs => self.logs(ui, &p),
        }
    }

    fn overview(&mut self, ui: &mut Ui, p: &Profile) {
        let pal = self.pal;
        page(ui, "overview", |ui| {
            self.show_monitor(ui, p.id);
            self.rescue_banner(ui, p);
            self.spots_section(ui, p);
            let items = self.items(p.id);
            let n = |k: ContentKind, on: bool| items.iter().filter(|i| i.kind == k && i.present && (!on || i.enabled)).count();
            let mods = format!("{} on, {} installed", n(ContentKind::Mod, true), n(ContentKind::Mod, false));
            let packs = format!("{} on, {} installed", n(ContentKind::ResourcePack, true), n(ContentKind::ResourcePack, false));
            let shaders = format!("{} on, {} installed", n(ContentKind::Shader, true), n(ContentKind::Shader, false));
            let java = match (self.java_reqs.get(&p.game_version), &self.javas) {
                (Some(Load::Ready(r)), Some(j)) => match java::pick(&p.java, r, j) { java::Pick::Ready(j, None) => format!("Java {} is ready", j.version), java::Pick::Ready(_, Some(n)) => n, java::Pick::Missing(m) => m },
                (Some(Load::Failed(e)), _) => format!("Could not be checked. {e}"),
                _ => "Checking".into(),
            };
            card(&pal).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().interact_size.y = 20.0;
                let played = p.last_played.map(|t| format!("{}, {} in total", ago(t), span(p.play_seconds))).unwrap_or_else(|| "Not yet".into());
                let kind = if p.snapshot { " (snapshot)" } else { "" };
                let all = [("Last played", played), ("Minecraft", format!("{}{kind}", p.game_version)), ("Loader", p.loader.label()), ("Renderer", self.renderer_of(p.id)), ("Account", self.accounts.current().map(|a| a.name.clone()).unwrap_or_else(|| "Not signed in".into())), ("Mods", mods), ("Resource packs", packs), ("Shaders", shaders), ("Memory limit", format!("{:.2} GB", p.memory_mb as f32 / 1024.0)), ("Java", java)];
                // Side by side where there is room, so that everything is seen at once.
                let part = |ui: &mut Ui, id: &str, v: &[(&str, String)]| { egui::Grid::new(id).num_columns(2).spacing([22.0, 9.0]).min_row_height(20.0).show(ui, |ui| for (k, v) in v { ui.label(muted(&pal, *k)); ui.add(egui::Label::new(v).wrap()); ui.end_row(); }); };
                if ui.available_width() > 720.0 * ui.text_style_height(&egui::TextStyle::Body) / 20.0 { ui.columns(2, |c| { part(&mut c[0], "facts-a", &all[..5]); part(&mut c[1], "facts-b", &all[5..]); }); } else { part(ui, "facts", &all); }
            });
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                if p.loader.kind != LoaderKind::Vanilla && ui.button("Find mods").clicked() { self.discover.show(ContentKind::Mod); self.go(Screen::Discover); }
                if ui.button("Find resource packs").clicked() { self.discover.show(ContentKind::ResourcePack); self.go(Screen::Discover); }
                if ui.button("Renderer and performance").clicked() { self.go(Screen::Performance); }
                if ui.button("Back up").clicked() { self.dialog = Some(Dialog::Backup { id: p.id, worlds: true }); }
                if ui.button("Open game folder").clicked() { open_folder(&p.game_dir(&self.be.paths)); }
                if ui.button("Open screenshots").clicked() { open_folder(&p.game_dir(&self.be.paths).join("screenshots")); }
            });
            self.shots(ui, p, 4);
        });
    }

    /// Shaders only work through Iris, and Iris only with OpenGL.
    fn shader_notice(&mut self, ui: &mut Ui, p: &Profile) {
        const IRIS: &str = "YL57xq9U";
        let pal = self.pal;
        ui.add(egui::Label::new(muted(&pal, "One shader pack can be on at a time. Shaders can lower the frame rate a lot, and you can switch them off at any moment.")).wrap());
        let iris = self.items(p.id).iter().find(|i| i.mod_id.as_deref() == Some(northstar_core::shaders::IRIS)).map(|i| i.enabled);
        if northstar_core::renderer::vulkanmod(self.items(p.id)).is_some_and(|v| v.enabled) { notice(ui, &pal, Icon::Warning, pal.warn, "This profile uses VulkanMod, which does not run OpenGL shader packs."); }
        else if p.loader.kind == LoaderKind::Vanilla { notice(ui, &pal, Icon::Warning, pal.warn, "Shader packs need the Iris mod, and mods need Fabric or Quilt. This profile has no mod loader."); }
        else if iris != Some(true) {
            notice(ui, &pal, Icon::Warning, pal.warn, if iris.is_some() { "Shader packs need the Iris mod, which is switched off in this profile." } else { "Shader packs need the Iris mod, which is not in this profile." });
            if iris.is_none() && ui.add_enabled(self.settings.privacy.modrinth, egui::Button::new("Review Iris install")).clicked() { self.open_plan(p.id, Provider::Modrinth, ContentKind::Mod, vec![Request { project: IRIS.into(), version: None }]); }
        }
    }

    fn content_tab(&mut self, ui: &mut Ui, p: &Profile, kind: ContentKind) {
        let pal = self.pal;
        let (word, ext) = match kind { ContentKind::Mod => ("mods", ".jar"), ContentKind::Shader => ("shaders", ".zip"), _ => ("packs", ".zip") };
        let packs = kind == ContentKind::ResourcePack;
        let dir = p.game_dir(&self.be.paths);
        let locked = self.running.contains_key(&p.id);
        ui.horizontal_wrapped(|ui| {
            let focus = self.wants_focus();
            let r = ui.add(TextEdit::singleline(&mut self.details.search).desired_width(200.0).hint_text(format!("Filter {word}"))).accessible_name("Filter this list");
            if focus { r.request_focus(); }
            if primary(ui, &pal, &format!("Find {word}")).clicked() { self.discover.show(kind); self.go(Screen::Discover); }
            if ui.button("Add file").on_hover_text(format!("Add a {ext} from your computer")).clicked() { self.be.pick(Pick::Content(kind), String::new()); }
            if ui.add_enabled(!self.details.checking && self.settings.privacy.modrinth, egui::Button::new(if self.details.checking { "Checking" } else { "Check for updates" })).on_disabled_hover_text("Already checking, or Modrinth is switched off in Settings › Privacy").clicked() { self.details.checking = true; self.details.updates = None; self.be.load_updates(p.clone()); }
            let up: Vec<_> = match &self.details.updates { Some(Ok(u)) => self.items(p.id).iter().filter(|i| i.kind == kind).filter_map(|i| u.new.get(&i.id)).map(|v| Request { project: v.project_id.clone(), version: Some(v.id.clone()) }).collect(), _ => vec![] };
            if !up.is_empty() && ui.button(format!("Update all ({})", up.len())).clicked() { self.open_plan(p.id, Provider::Modrinth, kind, up); }
            if kind == ContentKind::Mod && ui.button("Open config folder").clicked() { open_folder(&dir.join("config")); }
        });
        if packs { ui.label(muted(&pal, "Resource packs change how the game looks and sounds. They don't change server rules or game logic. Packs higher in the list are applied on top of those below.")); }
        if kind == ContentKind::Shader { self.shader_notice(ui, p); }
        if locked { notice(ui, &pal, Icon::Warning, pal.warn, "Minecraft is running. What you add or remove now waits until it closes. Switching items on or off needs a closed game."); }
        self.pending_panel(ui, p);
        match &self.details.updates { Some(Err(e)) => { let t = format!("Updates could not be checked. {e}"); notice(ui, &pal, Icon::Warning, pal.warn, &t); } Some(Ok(u)) if u.new.is_empty() && u.gone.is_empty() => { ui.label(muted(&pal, "Everything from a known source is up to date.")); } _ => {} }
        ui.add_space(4.0);
        let mut list: Vec<ContentItem> = match self.content.get(&p.id) {
            Some(Load::Ready(v)) => v.iter().filter(|i| i.kind == kind).cloned().collect(),
            Some(Load::Failed(e)) => { let t = format!("The list could not be read. {e}"); notice(ui, &pal, Icon::Warning, pal.bad, &t); return; }
            _ => { ui.spinner(); return; }
        };
        if list.is_empty() {
            let (t, b) = match kind {
                ContentKind::Mod if p.loader.kind == LoaderKind::Vanilla => ("This profile has no mod loader", "Choose Fabric or Quilt in this profile's Settings tab to use mods."),
                ContentKind::Mod => ("No mods yet", "Find mods that fit this profile, add a .jar from your computer, or drop one on this window."),
                ContentKind::Shader => ("No shader packs yet", "Find shaders that fit this version, or add a .zip from your computer."),
                _ => ("No resource packs yet", "Find packs that fit this version, add a .zip from your computer, or drop one on this window."),
            };
            empty(ui, &pal, t, b, None);
            return;
        }
        let q = self.details.search.to_lowercase();
        list.retain(|i| q.is_empty() || i.title.to_lowercase().contains(&q) || i.file_name.to_lowercase().contains(&q));
        let order = if packs { options::active_packs(&self.be.paths, p) } else { vec![] };
        if packs { list.sort_by_key(|i| match order.iter().position(|o| o == &i.file_name) { Some(n) => (0, order.len() - n, String::new()), None => (1, 0, i.title.to_lowercase()) }); }
        let fmt = if packs { content::pack_format(&self.be.paths, p) } else { None };
        // Only what is still in this list counts, whether or not the filter shows it.
        let here: Vec<uuid::Uuid> = self.items(p.id).iter().filter(|i| i.kind == kind && self.details.picked.contains(&i.id)).map(|i| i.id).collect();
        ui.horizontal_wrapped(|ui| {
            count_label(ui, &pal, here.len(), &if here.is_empty() { "Tick boxes to select several".into() } else { format!("{} selected", here.len()) });
            if ui.button("Select all visible").clicked() { self.details.picked.extend(list.iter().map(|i| i.id)); }
            if !here.is_empty() {
                if ui.button("Clear selection").clicked() { self.details.picked.clear(); }
                let free = self.job_for(p.id).is_none();
                ui.add_enabled_ui(free, |ui| if danger(ui, &pal, "Delete selected").clicked() { self.dialog = Some(Dialog::RemoveItems { profile: p.id, items: here.clone() }); });
            }
        });
        ui.add_space(4.0);
        let long = list.len() > 40;
        page(ui, "content", |ui| {
            if list.is_empty() { ui.label(muted(&pal, "Nothing matches the filter.")); }
            for i in &list {
                // Long lists draw only what is visible. A row keeps its place with the height it had before.
                if let Some(h) = self.details.heights.get(&i.id).filter(|_| long) {
                    let r = egui::Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), *h));
                    if !ui.is_rect_visible(r.expand(120.0)) { ui.allocate_space(r.size()); continue; }
                }
                let on = self.details.picked.contains(&i.id);
                let mut frame = card(&pal).inner_margin(egui::Margin::symmetric(14, 10));
                if on { frame = frame.stroke(egui::Stroke::new(1.5, pal.star)); }
                let r = frame.show(ui, |ui| { ui.set_width(ui.available_width()); self.content_row(ui, p, i, locked, &order, fmt) }).response.rect;
                self.details.heights.insert(i.id, r.height());
                if corner_tick(ui, r, on, &format!("Select {}", i.title)) { if on { self.details.picked.remove(&i.id); } else { self.details.picked.insert(i.id); } }
            }
        });
    }

    fn content_row(&mut self, ui: &mut Ui, p: &Profile, i: &ContentItem, locked: bool, order: &[String], fmt: Option<u32>) {
        let (pal, kind) = (self.pal, i.kind);
        let packs = kind == ContentKind::ResourcePack;
        ui.horizontal(|ui| {
            let mut on = i.enabled;
            ui.add_enabled_ui(!locked && i.present, |ui| if switch(ui, &pal, &mut on, &format!("{} enabled", i.title)).changed() {
                let mut q = p.clone();
                let r = content::set_enabled(&self.be.paths, &mut q, i.id, on);
                self.report(r);
                self.upsert(q.clone());
                // Reflect the change at once; the reload below confirms it.
                if let Some(Load::Ready(v)) = self.content.get_mut(&p.id) { if let Some(x) = v.iter_mut().find(|x| x.id == i.id) { x.enabled = on; } }
                self.refresh_content(&q);
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(30.0);
                let more = icon_button(ui, &pal, Icon::More, &format!("More actions for {}", i.title));
                egui::Popup::menu(&more).show(|ui| {
                    ui.set_min_width(190.0);
                    if let Some(u) = i.source.page() { if ui.button(format!("Open {} page", i.source.label())).on_hover_text(u).clicked() { ui.ctx().open_url(egui::OpenUrl::new_tab(u)); } }
                    if ui.add_enabled(i.present, egui::Button::new("Show file")).clicked() { reveal(&content::path_of(&self.be.paths, p, i)); }
                    if kind == ContentKind::Mod && ui.button("Show its config").clicked() { self.details.search = i.title.clone(); self.open_profile(p.id, Tab::Config); }
                    ui.separator();
                    if ui.button(RichText::new("Remove").color(pal.bad)).clicked() { self.dialog = Some(Dialog::RemoveItem { profile: p.id, item: i.id }); }
                });
                if packs && i.enabled {
                    let at = order.iter().position(|o| o == &i.file_name);
                    for (icn, l, d) in [(Icon::Down, "Move down", -1i32), (Icon::Up, "Move up", 1)] {
                        let to = at.map(|a| a as i32 + d).filter(|t| (0..order.len() as i32).contains(t));
                        if icon_button_if(ui, &pal, to.is_some() && !locked, icn, &format!("{l}: {}", i.title)).clicked() {
                            let mut o = order.to_vec();
                            o.swap(at.unwrap(), to.unwrap() as usize);
                            let mut q = p.clone();
                            let r = options::set_active_packs(&self.be.paths, &mut q, &o, &[]);
                            self.report(r);
                            self.upsert(q);
                        }
                    }
                }
                let (new, gone) = match &self.details.updates { Some(Ok(u)) => (u.new.get(&i.id).cloned(), u.gone.contains(&i.id)), _ => (None, false) };
                if let (Some(v), Some(from)) = (new, i.source.provider()) { if ui.button(format!("Update to {}", v.version_number.chars().take(28).collect::<String>())).clicked() { self.open_plan(p.id, from, kind, vec![Request { project: v.project_id, version: Some(v.id) }]); } }
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add(egui::Label::new(RichText::new(&i.title).font(theme::strong(15.0)).color(if i.enabled { pal.text } else { pal.muted })).truncate());
                    let from = match &i.source { Source::Local { original_name } if original_name.is_empty() => "Local file".into(), Source::Local { original_name } => format!("Added by you: {original_name}"), s => s.label().to_owned() };
                    let mut t = vec![if i.enabled { "On".to_owned() } else { "Off".into() }];
                    if !i.version.is_empty() { t.push(i.version.clone()); }
                    t.push(from);
                    if i.dependency { t.push("Added as a dependency".into()); }
                    t.push(size(i.size));
                    if i.fit == Fit::Unverified && kind == ContentKind::Mod { t.push("Compatibility not verified".into()); }
                    ui.add(egui::Label::new(muted(&pal, t.join(" · "))).truncate());
                    let mut say = |t: String, c| { ui.add(egui::Label::new(RichText::new(t).color(c)).wrap()); };
                    if !i.present { say("The file is missing from the folder. Remove the entry, then install it again.".into(), pal.bad); }
                    if let Fit::No(w) = &i.fit { if !packs { say(format!("Incompatible: {w}"), pal.warn); } }
                    for c in &i.conflicts { say(format!("Conflict: {c}"), pal.warn); }
                    if gone { say(format!("This file is no longer offered on {}. It keeps working here, but gets no updates.", i.source.label()), pal.warn); }
                    if packs && !content::pack_fits(i, fmt) { say("Made for a different Minecraft version. Textures may be missing or wrong.".into(), pal.warn); }
                });
            });
        });
    }

    fn profile_settings(&mut self, ui: &mut Ui, p: &Profile) {
        let pal = self.pal;
        let mut d = self.details.draft.clone().unwrap_or_else(|| p.clone());
        // Fields that other actions may have changed meanwhile are not part of this form.
        (d.last_played, d.play_seconds, d.pending_options, d.renderer_trial, d.menu_plain) = (p.last_played, p.play_seconds, p.pending_options.clone(), p.renderer_trial.clone(), p.menu_plain);
        page(ui, "profile-settings", |ui| {
            let mut ok = true;
            subheading(ui, "Version");
            row(ui, &pal, "Name", "", |ui| ui.add(TextEdit::singleline(&mut d.name).desired_width(280.0).char_limit(60)).accessible_name("Name"));
            if let Err(e) = profile::check_name(&d.name) { ok = false; notice(ui, &pal, Icon::Warning, pal.bad, &e.to_string()); }
            let versions: Vec<_> = self.manifest.ready().map(|m| m.0.listed(self.settings.show_snapshots || d.snapshot).map(|v| (v.id.clone(), v.kind)).collect()).unwrap_or_default();
            row(ui, &pal, "Minecraft version", "Changing it can break worlds and mods. Duplicate the profile first if it matters to you.", |ui| ComboBox::from_id_salt("edit-version").selected_text(&d.game_version).width(200.0).height(300.0).show_ui(ui, |ui| for (id, k) in &versions {
                if ui.selectable_label(&d.game_version == id, if *k == VersionKind::Snapshot { format!("{id} (snapshot)") } else { id.clone() }).clicked() { d.game_version = id.clone(); d.snapshot = *k != VersionKind::Release; d.loader.version.clear(); }
            }).response.accessible_name("Minecraft version"));
            row(ui, &pal, "Mod loader", "Fabric and Quilt let the game load mods.", |ui| for k in LoaderKind::ALL.into_iter().rev() { if ui.add(egui::Button::selectable(d.loader.kind == k, k.name()).frame_when_inactive(true)).clicked() && d.loader.kind != k { d.loader.kind = k; d.loader.version.clear(); } });
            if d.loader.kind != LoaderKind::Vanilla {
                let mut v = (!d.loader.version.is_empty()).then(|| d.loader.version.clone());
                let game = d.game_version.clone();
                ok &= self.loader_picker(ui, d.loader.kind, &game, &mut v) || d.loader == p.loader;
                d.loader.version = v.unwrap_or_default();
            }
            if (d.game_version != p.game_version || d.loader.kind != p.loader.kind) && self.mod_count(p.id) > 0 { notice(ui, &pal, Icon::Warning, pal.warn, "Your installed mods were chosen for the current version and loader. After saving, check for updates in the Mods tab and switch off what no longer fits."); }

            subheading(ui, "Java and memory");
            memory_slider(ui, &pal, &mut d.memory_mb);
            ui.add_space(8.0);
            self.need_java_req(&d.game_version);
            let req = self.java_reqs.get(&d.game_version).and_then(|r| r.ready()).cloned();
            let found = self.javas.clone().unwrap_or_default();
            let about = req.as_ref().map(|r| format!("Minecraft {} is made for Java {}.", d.game_version, r.major_version)).unwrap_or_else(|| "The required version is being looked up.".into());
            row(ui, &pal, "Java", &about, |ui| {
                if ui.button("Choose folder").clicked() { self.details.draft = Some(d.clone()); self.be.pick(Pick::JavaFolder(p.id), String::new()); }
                let cur = match &d.java { JavaChoice::Auto => "Choose automatically".to_owned(), JavaChoice::Custom(h) => java::inspect(h).map(|j| format!("Java {}", j.version)).unwrap_or_else(|| "Missing".into()) };
                ComboBox::from_id_salt("java").selected_text(cur).width(210.0).show_ui(ui, |ui| {
                    ui.selectable_value(&mut d.java, JavaChoice::Auto, "Choose automatically");
                    for j in &found { ui.selectable_value(&mut d.java, JavaChoice::Custom(j.home.clone()), format!("Java {}{}", j.version, if j.managed { " (NorthstarClient)" } else { "" })).on_hover_text(j.home.display().to_string()); }
                }).response.accessible_name("Java");
            });
            if let Some(r) = &req { if self.javas.is_some() { match java::pick(&d.java, r, &found) {
                java::Pick::Missing(m) => { notice(ui, &pal, Icon::Warning, pal.warn, &m); if ui.button(format!("Install matching Java {}", r.major_version)).on_hover_text("Downloads Mojang's Java into NorthstarClient's folder. Windows settings are not changed.").clicked() { d.java = JavaChoice::Auto; self.be.install_java(r.component.clone(), r.major_version, self.threads(), None); self.toast(true, "Java is downloading. See Downloads for progress."); } }
                java::Pick::Ready(_, Some(n)) => notice(ui, &pal, Icon::Warning, pal.warn, &n),
                java::Pick::Ready(j, None) => { ui.label(muted(&pal, format!("Using Java {} from {}", j.version, j.home.display()))); }
            } } }
            row(ui, &pal, "JVM arguments", "Optional, for experts. Leave this empty to use the settings Mojang recommends for the version.", |ui| {
                if ui.add_enabled(!d.jvm_args.is_empty(), egui::Button::new("Reset")).on_hover_text("Back to the recommended arguments").clicked() { d.jvm_args.clear(); }
                ui.add(TextEdit::singleline(&mut d.jvm_args).desired_width(260.0).font(egui::TextStyle::Monospace).align(egui::Align2::LEFT_CENTER).hint_text("Recommended")).accessible_name("JVM arguments");
            });
            if let Err(e) = validate_jvm_args(&d.jvm_args) { ok = false; notice(ui, &pal, Icon::Warning, pal.bad, &e.to_string()); }

            subheading(ui, "Window");
            row(ui, &pal, "Start in full screen", "", |ui| switch(ui, &pal, &mut d.fullscreen, "Start in full screen"));
            ui.add_enabled_ui(!d.fullscreen, |ui| row(ui, &pal, "Window size", "Width and height in pixels.", |ui| { ui.add(egui::DragValue::new(&mut d.window.1).range(480..=4320)).accessible_name("Window height"); ui.label("by"); ui.add(egui::DragValue::new(&mut d.window.0).range(640..=7680)).accessible_name("Window width"); }));

            subheading(ui, "In the game");
            self.stars_row(ui, &mut d);
            self.land_row(ui, &mut d);
            self.practice_row(ui, &mut d);
            self.menu_row(ui, &mut d);
            self.companion_row(ui, &mut d);

            ui.add_space(6.0);
            let changed = d != *p;
            ui.horizontal(|ui| {
                if primary_if(ui, &pal, ok && changed, "Save changes").clicked() {
                    if self.job_for(p.id).is_some() { self.toast(false, "Wait until the current task for this profile has finished"); } else {
                        d.name = d.name.trim().into();
                        // Switched on again: show it, whatever was chosen in the game before.
                        if d.menu && !p.menu { d.menu_plain = false; }
                        if self.profiles.iter().any(|q| q.id != d.id && q.name.eq_ignore_ascii_case(&d.name)) { let others: Vec<_> = self.profiles.iter().filter(|q| q.id != d.id).cloned().collect(); d.name = profile::unique_name(&others, &d.name); }
                        self.store(d.clone());
                        self.details.updates = None;
                        self.need_java_req(&d.game_version);
                        self.toast(true, "Saved");
                    }
                }
                if ui.add_enabled(changed, egui::Button::new("Undo changes")).clicked() { d = p.clone(); }
            });
            subheading(ui, "Maintenance");
            row(ui, &pal, "Repair game files", "Checks every shared game file against Mojang's checksums and downloads damaged ones again. Your mods and worlds are not touched.", |ui| if ui.button("Repair").clicked() { self.be.prepare(p.clone(), self.threads(), true); self.screen = Screen::Downloads; });
            row(ui, &pal, "Delete profile", "Moves it to the Windows recycle bin.", |ui| if danger(ui, &pal, "Delete").clicked() { self.dialog = Some(Dialog::Delete { id: p.id, backup: false }); });
        });
        let same = self.profile(p.id).is_some_and(|q| *q == d);
        self.details.draft = (!same).then_some(d);
    }

    fn configs(&mut self, ui: &mut Ui, p: &Profile) {
        let pal = self.pal;
        let Some(files) = self.details.configs.clone() else {
            if self.details.text_edits.insert("loading".into(), String::new()).is_none() { self.be.load_configs(p.clone()); }
            ui.horizontal(|ui| { ui.spinner(); ui.label("Reading config files"); });
            return;
        };
        ui.horizontal_wrapped(|ui| {
            let focus = self.wants_focus();
            let r = ui.add(TextEdit::singleline(&mut self.details.search).desired_width(280.0).hint_text("Search all mod settings")).accessible_name("Search all mod settings");
            if focus { r.request_focus(); }
            if ui.button("Refresh").clicked() { self.details.configs = None; self.details.text_edits.clear(); }
            if ui.button("Open config folder").clicked() { open_folder(&p.game_dir(&self.be.paths).join("config")); }
        });
        ui.label(muted(&pal, "These values come straight from the files your mods wrote. NorthstarClient shows a description, range or list of choices only when the file contains one. Changes take effect at the next start, and the previous file is kept in the profile's backups."));
        if files.is_empty() { empty(ui, &pal, "No config files yet", "Most mods create their config file the first time the game runs with them. Play once, then come back.", None); return; }
        let q = self.details.search.to_lowercase();
        let locked = self.running.contains_key(&p.id);
        if locked { notice(ui, &pal, Icon::Warning, pal.warn, "Minecraft is running. Close it to change these settings."); }
        let mut save = None;
        page(ui, "configs", |ui| {
            let mut any = false;
            for f in &files {
                let owner = f.owner.clone().unwrap_or_else(|| "Other files".into());
                let whole = q.is_empty() || owner.to_lowercase().contains(&q) || f.rel.to_lowercase().contains(&q);
                let show: Vec<_> = f.entries.iter().filter(|e| whole || e.label().to_lowercase().contains(&q) || e.path.join(".").to_lowercase().contains(&q) || e.about.to_lowercase().contains(&q)).collect();
                if !whole && show.is_empty() { continue; }
                any = true;
                egui::CollapsingHeader::new(RichText::new(format!("{owner}: {}", f.rel)).font(theme::strong(15.0))).id_salt(&f.rel).default_open(!q.is_empty() || files.len() < 4).show(ui, |ui| {
                    ui.horizontal(|ui| { if ui.button("Open file").clicked() { open_text(&f.file); } if ui.button("Show in folder").clicked() { reveal(&f.file); } });
                    if let Some(x) = &f.problem { ui.label(muted(&pal, x)); }
                    let mut section = String::new();
                    ui.add_enabled_ui(!locked, |ui| for e in show {
                        if e.section() != section { section = e.section(); subheading(ui, &section); }
                        let key = format!("{}|{}", f.rel, e.path.join("."));
                        let mut about = e.about.clone();
                        if let Some((lo, hi)) = e.range { about += &format!("{}Allowed: {}", if about.is_empty() { "" } else { " " }, match (lo == f64::MIN, hi == f64::MAX) { (false, false) => format!("{lo} to {hi}"), (false, true) => format!("{lo} or more"), _ => format!("{hi} or less") }); }
                        row(ui, &pal, &e.label(), &about, |ui| match &e.value {
                            Val::Bool(b) => { let mut b = *b; if switch(ui, &pal, &mut b, &e.label()).changed() { save = Some((f.clone(), e.clone(), Val::Bool(b))); } }
                            Val::Text(t) if !e.allowed.is_empty() => { let mut t = t.clone(); let old = t.clone(); ComboBox::from_id_salt(&key).selected_text(&t).show_ui(ui, |ui| for a in &e.allowed { ui.selectable_value(&mut t, a.clone(), a); }).response.accessible_name(e.label()); if t != old { save = Some((f.clone(), e.clone(), Val::Text(t))); } }
                            v => {
                                let shown = match v { Val::Int(i) => i.to_string(), Val::Float(x) => x.to_string(), Val::Text(t) => t.clone(), Val::Bool(_) => unreachable!() };
                                let buf = self.details.text_edits.entry(key).or_insert_with(|| shown.clone());
                                let r = ui.add(TextEdit::singleline(buf).desired_width(if matches!(v, Val::Text(_)) { 240.0 } else { 110.0 })).accessible_name(e.label());
                                if *buf != shown {
                                    let new = match v { Val::Int(_) => buf.trim().parse().ok().map(Val::Int), Val::Float(_) => buf.trim().parse().ok().map(Val::Float), _ => Some(Val::Text(buf.clone())) };
                                    let check = new.ok_or_else(|| northstar_core::Error::invalid(format!("Enter a {}", v.kind().to_lowercase()))).and_then(|n| e.check(&n).map(|_| n));
                                    match check { Ok(n) => if ui.button("Save").clicked() || r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { save = Some((f.clone(), e.clone(), n)); }, Err(x) => { ui.label(RichText::new(x.to_string()).color(pal.bad)); } }
                                }
                            }
                        });
                    });
                });
            }
            if !any { ui.label(muted(&pal, "No setting matches your search.")); }
        });
        if let Some((f, e, v)) = save {
            let r = modconfig::save(&self.be.paths, p, &f, &e, &v);
            if self.report(r).is_some() { self.toast(true, format!("{} saved", e.label())); }
            self.be.load_configs(p.clone());
        }
    }

    fn files(&mut self, ui: &mut Ui, p: &Profile) {
        let pal = self.pal;
        let g = p.game_dir(&self.be.paths);
        page(ui, "files", |ui| {
            for (n, a, d) in [("Game folder", "Everything that belongs to this profile.", g.clone()), ("Worlds", "One folder for each world. The button on the Overview tab backs them up too.", g.join("saves")), ("Mods", "", g.join("mods")), ("Configs", "Settings files of your mods.", g.join("config")), ("Resource packs", "", g.join("resourcepacks")), ("Shader packs", "", g.join("shaderpacks")), ("Screenshots", "Pictures taken with F2.", g.join("screenshots")), ("Backups", "Older versions of changed files, kept by NorthstarClient.", p.backups(&self.be.paths))] {
                row(ui, &pal, n, a, |ui| if ui.button("Open").on_hover_text(d.display().to_string()).clicked() { open_folder(&d); });
            }
            self.shots(ui, p, 12);
        });
    }

    /// The newest screenshots. A click shows the file in its folder.
    fn shots(&mut self, ui: &mut Ui, p: &Profile, most: usize) {
        let pal = self.pal;
        if self.details.shots.is_none() { self.details.shots = Some(vec![]); self.be.load_shots(p.clone()); }
        let shots = self.details.shots.clone().unwrap_or_default();
        if !shots.is_empty() {
            subheading(ui, "Recent screenshots");
            ui.horizontal_wrapped(|ui| for (f, n) in shots.iter().take(most) {
                let t = self.image(&f.to_string_lossy());
                let (r, resp) = ui.allocate_exact_size(vec2(192.0, 108.0), Sense::click());
                let name = f.file_name().unwrap_or_default().to_string_lossy().into_owned();
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, format!("Show screenshot {name}")));
                ui.painter().rect_filled(r, 8, pal.raised);
                if let Some(t) = t { let s = t.resolution_vec2(); let k = (r.width() / s.x).max(r.height() / s.y); let part = r.size() / (s * k); egui::Image::new(&t).uv(egui::Rect::from_center_size(egui::pos2(0.5, 0.5), part)).corner_radius(8).paint_at(ui, r); }
                ui.painter().rect_stroke(r, 8, egui::Stroke::new(1.0, egui::Color32::from_white_alpha(26)), egui::StrokeKind::Inside);
                if resp.has_focus() || resp.hovered() { ui.painter().rect_stroke(r, 8, egui::Stroke::new(2.0, pal.star), egui::StrokeKind::Inside); }
                if resp.on_hover_text(format!("{name}, {}", size(*n))).clicked() { reveal(f); }
            });
        }
    }

    fn logs(&mut self, ui: &mut Ui, p: &Profile) {
        let pal = self.pal;
        if self.details.logs.is_none() { self.details.logs = Some(vec![]); self.be.load_logs(p.clone()); }
        let list = self.details.logs.clone().unwrap_or_default();
        if list.is_empty() { if empty(ui, &pal, "No logs yet", "Minecraft writes a log every time it runs, and a report when it crashes.", Some("Look again")) { self.details.logs = None; } return; }
        ui.horizontal_wrapped(|ui| {
            let cur = self.details.log.as_ref().and_then(|l| list.iter().find(|x| x.1 == l.0)).map(|x| x.0.clone()).unwrap_or_else(|| "Choose a log".into());
            ComboBox::from_id_salt("log").selected_text(cur).width(360.0).show_ui(ui, |ui| for (n, f, t) in &list {
                let when = t.duration_since(std::time::UNIX_EPOCH).map(|d| ago(d.as_secs() as i64)).unwrap_or_default();
                if ui.selectable_label(self.details.log.as_ref().is_some_and(|l| &l.0 == f), format!("{n} ({when})")).clicked() { self.details.log = Some((f.clone(), None)); self.be.load_log_text(f.clone()); }
            }).response.accessible_name("Log file");
            if ui.button("Refresh").clicked() { self.details.logs = None; if let Some(l) = &mut self.details.log { l.1 = None; self.be.load_log_text(l.0.clone()); } }
            if let Some((f, Some(Ok(t)))) = &self.details.log {
                let (f, t) = (f.clone(), t.clone());
                if ui.button("Copy").on_hover_text("Personal details are removed").clicked() { ui.ctx().copy_text(t); self.toast(true, "Copied without personal details"); }
                if ui.button("Show file").clicked() { reveal(&f); }
            }
        });
        // The readable log first; the raw output only matters when the game never got that far.
        if self.details.log.is_none() { let f = list.iter().find(|l| l.1.ends_with("logs/latest.log")).unwrap_or(&list[0]).1.clone(); self.details.log = Some((f.clone(), None)); self.be.load_log_text(f); }
        ui.label(muted(&pal, "Tokens, addresses and your Windows user name are hidden here. The files on disk are not changed, so check them before sharing."));
        match &self.details.log { Some((_, Some(Ok(t)))) => log_box(ui, "log-text", t, (ui.available_height() - 40.0).max(160.0)), Some((_, Some(Err(e)))) => notice(ui, &pal, Icon::Warning, pal.bad, e), _ => { ui.spinner(); } }
    }
}
