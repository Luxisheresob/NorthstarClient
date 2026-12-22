//! Library: the chosen profile up front, every other profile one click below. Also the crash page.
use crate::backend::{Pick, open_text};
use crate::dialogs::Dialog;
use crate::widgets::*;
use crate::{App, Load, Screen, Tab, page, theme};
use egui::{Align, Layout, RichText, Sense, Ui, vec2};
use northstar_core::content::ContentKind;
use northstar_core::crash;
use northstar_core::launch::Place;
use northstar_core::profile::Profile;
use northstar_core::spots::Spot;
use uuid::Uuid;

impl App {
    pub(crate) fn library(&mut self, ui: &mut Ui) {
        page(ui, "library", |ui| {
            if let Load::Failed(e) = &self.manifest { let t = format!("Mojang's version list could not be loaded. {e}. You can still play installed profiles."); notice(ui, &self.pal, Icon::Warning, self.pal.warn, &t); ui.add_space(8.0); }
            let Some(p) = self.selected().cloned() else {
                let pal = self.pal;
                heading(ui, "Library");
                self.update_card(ui);
                if empty(ui, &pal, "Create your first profile", "A profile is a separate Minecraft installation with its own version, mods, worlds and settings. You can have as many as you like.", Some("New profile")) { self.new_profile(); }
                ui.vertical_centered(|ui| if ui.button("Import from another launcher").clicked() { self.open_elsewhere(); });
                return;
            };
            self.hero(ui, &p);
            ui.add_space(18.0);
            self.rescue_banner(ui, &p);
            // One question at a time.
            if !self.update_card(ui) { self.badge_question(ui); }
            ui.horizontal(|ui| {
                subheading(ui, "Profiles");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("New profile").on_hover_text("Ctrl+N").clicked() { self.new_profile(); }
                    if ui.button("Import").on_hover_text("From another launcher or a .mrpack file").clicked() { self.open_elsewhere(); }
                });
            });
            let mut all = self.profiles.clone();
            // What was played last is what is wanted next.
            all.sort_by(|a, b| b.last_played.cmp(&a.last_played).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
            if all.len() > 6 {
                let focus = self.wants_focus();
                let r = ui.add(egui::TextEdit::singleline(&mut self.find_profile).desired_width(260.0).hint_text("Filter profiles")).accessible_name("Filter profiles");
                if focus { r.request_focus(); }
                let q = self.find_profile.trim().to_lowercase();
                all.retain(|x| q.is_empty() || format!("{} {} {}", x.name, x.game_version, x.loader.label()).to_lowercase().contains(&q));
                if all.is_empty() { ui.label(muted(&self.pal, "No profile has this name, version or loader.")); }
            } else { self.find_profile.clear(); }
            for q in all { self.profile_row(ui, &q, q.id == p.id); }
        });
    }

    fn hero(&mut self, ui: &mut Ui, p: &Profile) {
        let pal = self.pal;
        let mut f = card(&pal).inner_margin(28);
        if !pal.high_contrast { f = f.fill(egui::Color32::TRANSPARENT).corner_radius(14); }
        let back = ui.painter().add(egui::Shape::Noop);
        let resp = f.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(204.0);
            let full = ui.max_rect();
            let (from, to) = if pal.high_contrast { ((full.width() * 0.42).min(380.0), -12.0) } else { (full.width() * 0.40, full.width() * 0.13) };
            let art = egui::Rect::from_min_max(egui::pos2(full.right() - from, full.top() - 12.0), egui::pos2(full.right() - to, full.top() + if pal.high_contrast { 190.0 } else { 104.0 }));
            // In the landscape's sky.
            if pal.high_contrast || full.width() > 760.0 { emblem(ui.painter(), art, p.id, &pal, 0.95); }
            ui.set_max_width((full.width() * 0.62).max(360.0));
            ui.add(egui::Label::new(RichText::new(&p.name).text_style(theme::display())).truncate());
            ui.horizontal_wrapped(|ui| {
                badge(ui, &format!("Minecraft {}", p.game_version), pal.text);
                if p.snapshot { badge(ui, "Snapshot", pal.warn); }
                badge(ui, &p.loader.label(), pal.ice);
                let n = self.mod_count(p.id);
                if p.loader.kind != northstar_core::loaders::LoaderKind::Vanilla { badge(ui, &format!("{n} mod{} on", if n == 1 { "" } else { "s" }), pal.muted); }
                for (k, w) in [(ContentKind::ResourcePack, "resource pack"), (ContentKind::Shader, "shader pack")] { let n = self.on_count(p.id, k); if n > 0 { badge(ui, &format!("{n} {w}{} on", if n == 1 { "" } else { "s" }), pal.muted); } }
                if p.renderer_trial.is_some() { badge(ui, &self.renderer_of(p.id), pal.warn); }
            });
            ui.add_space(2.0);
            let status = self.status_line(p);
            ui.label(muted(&pal, status));
            if let Some(a) = self.accounts.current() { ui.label(muted(&pal, format!("Plays with the account {}", a.name))); }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                self.play_controls(ui, p, true);
                self.go_on(ui, p);
                if ui.button("Open profile").clicked() { self.open_profile(p.id, Tab::Overview); }
            });
        });
        if !pal.high_contrast {
            let r = resp.response.rect.shrink(1.0);
            // Dark where the text stands, open to the landscape on the right.
            let (dark, half) = (pal.panel.gamma_multiply(0.95), if r.width() > 800.0 { r.width() * 0.62 } else { r.width() * 0.95 });
            let left = egui::Rect::from_min_size(r.min, vec2(half, r.height()));
            let shapes = vec![crate::scene::shape(ui, r, 13, scene_of(p.id), crate::scene::Kind::Wide), shade_side(left, 13, dark)];
            ui.painter().set(back, egui::Shape::Vec(shapes));
        }
        resp.response.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Group, true, format!("Selected profile {}", p.name)));
    }

    /// One click back to where the player was last.
    fn go_on(&mut self, ui: &mut Ui, p: &Profile) {
        if self.running.contains_key(&p.id) || self.job_for(p.id).is_some() { return; }
        let Some(s) = self.spots.get(&p.id).filter(|s| s.1).and_then(|s| s.0.first()).filter(|s| s.played.is_some()).cloned() else { return };
        let mut n: String = s.name.chars().take(26).collect();
        if n.len() < s.name.len() { n.push('…'); }
        let (t, about) = match s.place { Place::World(_) => (format!("Continue “{n}”"), "Starts Minecraft and opens this world"), Place::Server(_) => (format!("Join “{n}”"), "Starts Minecraft and joins this server") };
        if ui.button(t).on_hover_text(about).clicked() { self.start_in(p.id, false, false, Some(s.place)); }
    }

    /// Worlds and servers of a profile, each one click away.
    pub(crate) fn spots_section(&mut self, ui: &mut Ui, p: &Profile) {
        let Some((list, true)) = self.spots.get(&p.id).cloned() else { return };
        if list.is_empty() { return; }
        const FEW: usize = 6;
        ui.horizontal(|ui| {
            subheading(ui, "Jump back in");
            if list.len() > FEW { ui.with_layout(Layout::right_to_left(Align::Center), |ui| { if ui.button(if self.details.all_spots { "Show fewer".into() } else { format!("Show all {}", list.len()) }).clicked() { self.details.all_spots = !self.details.all_spots; } }); }
        });
        let busy = self.running.contains_key(&p.id) || self.job_for(p.id).is_some();
        let gap = ui.spacing().item_spacing.x;
        let w = ui.available_width();
        let cols = ((w + gap) / (280.0 + gap)).floor().clamp(1.0, 3.0);
        let each = vec2((w - gap * (cols - 1.0)) / cols - 0.5, 76.0);
        let n = if self.details.all_spots { list.len() } else { FEW };
        for line in list[..n.min(list.len())].chunks(cols as usize) { ui.horizontal(|ui| for s in line { self.spot(ui, p, s, each, busy); }); }
        ui.add_space(6.0);
    }
    fn spot(&mut self, ui: &mut Ui, p: &Profile, s: &Spot, each: egui::Vec2, busy: bool) {
        let pal = self.pal;
        let img = self.spot_image(&s.icon);
        let world = matches!(s.place, Place::World(_));
        let (r, resp) = ui.allocate_exact_size(each, if busy { Sense::hover() } else { Sense::click() });
        let what = if world { "World" } else { "Server" };
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, !busy, format!("{} {}", if world { "Play in the world" } else { "Join the server" }, s.name)));
        let hot = !busy && (resp.hovered() || resp.has_focus());
        let pt = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        pt.rect(r, 8, if hot { pal.raised } else { pal.panel }, if resp.has_focus() { egui::Stroke::new(2.0, pal.star) } else { egui::Stroke::new(1.0, pal.line.gamma_multiply(if pal.high_contrast { 1.0 } else if hot { 0.9 } else { 0.5 })) }, egui::StrokeKind::Inside);
        let pic = egui::Rect::from_min_size(r.min + vec2(10.0, 10.0), vec2(56.0, 56.0));
        pt.rect_filled(pic, 6, pal.rail);
        match img { Some(t) => egui::Image::new(&t).corner_radius(6).paint_at(ui, pic), None => { if !pal.high_contrast { crate::scene::show(ui, pic, 6, crate::scene::seed(&s.name), if world { crate::scene::Kind::Tile } else { crate::scene::Kind::Sky }); } if !world || pal.high_contrast { icon(&pt, pic.shrink(16.0), if world { Icon::World } else { Icon::Server }, pal.text); } } }
        let room = r.width() - 78.0 - 40.0;
        let line = |t: String, f: egui::FontId, c| { let mut j = egui::text::LayoutJob::simple_singleline(t, f, c); j.wrap = egui::text::TextWrapping::truncate_at_width(room); pt.layout_job(j) };
        let when = match s.played { Some(t) => format!("{what}, {}", ago(t)), None => what.into() };
        pt.galley(r.min + vec2(78.0, 17.0), line(s.name.clone(), theme::strong(15.0), pal.text), pal.text);
        pt.galley(r.min + vec2(78.0, 39.0), line(when, egui::FontId::proportional(13.0), pal.muted), pal.muted);
        icon(&pt, egui::Rect::from_center_size(egui::pos2(r.right() - 22.0, r.center().y), vec2(15.0, 15.0)), Icon::Play, if busy { pal.line } else if hot { pal.star } else { pal.muted });
        let resp = resp.on_hover_text(if busy { format!("{}. The profile is busy or running.", s.name) } else if world { format!("Start Minecraft and open “{}”", s.name) } else { format!("Start Minecraft and join “{}”", s.name) });
        if resp.clicked() { self.start_in(p.id, false, false, Some(s.place.clone())); }
    }

    pub(crate) fn status_line(&self, p: &Profile) -> String {
        if let Some(m) = self.running.get(&p.id) {
            let mut s = format!("Playing for {}", span((northstar_core::paths::now_unix() - m.since).max(0) as u64));
            if self.settings.show_monitor && m.memory > 0 { s += &format!(" · {:.1} GB memory · {:.0}% processor", m.memory as f32 / 1024.0, m.cpu); }
            return s;
        }
        if let Some(j) = self.job_for(p.id) { return if j.stage.is_empty() { "Working".into() } else { j.stage.clone() }; }
        match p.last_played { Some(t) => format!("Last played {} · {} in total", ago(t), span(p.play_seconds)), None => "Not played yet".into() }
    }

    /// Play, cancel or close, depending on what the profile is doing.
    pub(crate) fn play_controls(&mut self, ui: &mut Ui, p: &Profile, big: bool) {
        let pal = self.pal;
        if self.running.contains_key(&p.id) {
            badge(ui, "Running", pal.good);
            if ui.button("Force close").on_hover_text("Ends Minecraft without saving. Use it only when the game is frozen.").clicked() { self.dialog = Some(Dialog::ForceClose(p.id)); }
        } else if let Some(j) = self.job_for(p.id).cloned() {
            if big { crate::downloads::progress(ui, &pal, &j, 200.0); }
            if ui.add_enabled(!j.cancelling, egui::Button::new(if j.cancelling { "Cancelling" } else { "Cancel" })).clicked() { self.be.jobs.cancel(j.id); }
        } else if big {
            if play(ui, &pal).clicked() { self.launch(p.id); }
        } else if icon_button(ui, &pal, Icon::Play, &format!("Play {}", p.name)).clicked() { self.launch(p.id); }
    }

    fn profile_row(&mut self, ui: &mut Ui, p: &Profile, on: bool) {
        let pal = self.pal;
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 66.0), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::selected(egui::accesskit::Role::ListItem, true, on, format!("{}, Minecraft {}, {}", p.name, p.game_version, p.loader.label())));
        let stroke = if resp.has_focus() { egui::Stroke::new(2.0, pal.star) } else if on { egui::Stroke::new(1.0, pal.star.gamma_multiply(0.7)) } else { egui::Stroke::new(1.0, pal.line.gamma_multiply(if pal.high_contrast { 1.0 } else { 0.5 })) };
        ui.painter().rect(r, 8, if resp.hovered() { pal.raised.gamma_multiply(0.7) } else if on { pal.panel } else { pal.panel.gamma_multiply(if pal.high_contrast { 0.0 } else { 0.5 }) }, stroke, egui::StrokeKind::Inside);
        portrait(ui, egui::Rect::from_min_size(r.min + vec2(12.0, 9.0), vec2(56.0, 48.0)), p.id, &pal);
        let inner = egui::Rect::from_min_max(r.min + vec2(84.0, 10.0), r.max - vec2(10.0, 8.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner).layout(Layout::right_to_left(Align::Center)), |ui| {
            self.profile_menu(ui, p);
            self.play_controls(ui, p, false);
            let w = ui.available_width();
            if w > 560.0 { let s = match self.running.get(&p.id) { Some(_) => String::new(), None => p.last_played.map(ago).unwrap_or_else(|| "Not played yet".into()) }; ui.add_space(12.0); ui.label(muted(&pal, s)); }
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.add(egui::Label::new(RichText::new(&p.name).font(theme::strong(16.0))).truncate().selectable(false).sense(Sense::hover()));
                let mut d = format!("{}{} · {}", p.game_version, if p.snapshot { " snapshot" } else { "" }, p.loader.label());
                if p.loader.kind != northstar_core::loaders::LoaderKind::Vanilla { let n = self.mod_count(p.id); d += &format!(" · {n} mod{} on", if n == 1 { "" } else { "s" }); }
                ui.add(egui::Label::new(muted(&pal, d)).truncate().selectable(false).sense(Sense::hover()));
            });
        });
        ui.advance_cursor_after_rect(r);
        if resp.double_clicked() { self.open_profile(p.id, Tab::Overview); } else if resp.clicked() { self.select(p.id); }
    }

    pub(crate) fn profile_menu(&mut self, ui: &mut Ui, p: &Profile) {
        let b = icon_button(ui, &self.pal, Icon::More, &format!("More actions for {}", p.name));
        egui::Popup::menu(&b).accessible_name("Profile actions").show(|ui| {
            ui.set_min_width(170.0);
            if ui.button("Open").clicked() { self.open_profile(p.id, Tab::Overview); }
            if ui.button("Edit").clicked() { self.open_profile(p.id, Tab::Settings); }
            if ui.add_enabled(!self.running.contains_key(&p.id) && self.job_for(p.id).is_none(), egui::Button::new("Start in Safe Mode")).clicked() { self.open_safe_mode(p); }
            if ui.button("Rename").clicked() { self.dialog = Some(Dialog::Rename { id: p.id, name: p.name.clone() }); }
            if ui.button("Duplicate").clicked() { self.dialog = Some(Dialog::Duplicate { id: p.id, name: p.name.clone(), worlds: false }); }
            if ui.button("Export").clicked() { self.dialog = Some(Dialog::Export { id: p.id, opts: Default::default() }); }
            if ui.button("Back up").clicked() { self.dialog = Some(Dialog::Backup { id: p.id, worlds: true }); }
            ui.separator();
            if ui.add(egui::Button::new(RichText::new("Delete").color(self.pal.bad))).clicked() { self.dialog = Some(Dialog::Delete { id: p.id, backup: false }); }
        });
    }

    pub(crate) fn crash_view(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let Some((id, d)) = self.crash.clone() else { self.screen = Screen::Library; return };
        let p = self.profile(id).cloned();
        page(ui, "crash", |ui| {
            if ui.button("Back to library").clicked() { self.screen = Screen::Library; }
            ui.add_space(8.0);
            ui.horizontal(|ui| { let (r, _) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::hover()); icon(ui.painter(), r, Icon::Warning, pal.warn); heading(ui, &d.title); });
            if let Some(p) = &p { ui.label(muted(&pal, format!("{} · Minecraft {} · {}", p.name, p.game_version, p.loader.label()))); }
            ui.add_space(4.0);
            ui.label(&d.summary);
            if let Some(r) = &d.renderer { ui.label(format!("Renderer: {r}")); }
            subheading(ui, "What you can try");
            for (i, s) in d.steps.iter().enumerate() { ui.horizontal_top(|ui| { ui.label(muted(&pal, format!("{}.", i + 1))); ui.add(egui::Label::new(s).wrap()); }); }
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if let Some(p) = &p {
                    if d.can_undo && p.renderer_trial.is_some() && primary(ui, &pal, "Go back to the previous renderer").clicked() { self.be.undo_renderer(p.clone()); self.screen = Screen::Library; }
                    let undo = self.rescue.get(&p.id).filter(|v| v.state.failed && !d.can_undo).and_then(|v| v.undo().cloned());
                    if let Some((pt, _)) = &undo { if primary(ui, &pal, &format!("Go back to before “{}”", pt.reason)).clicked() { self.be.roll_back(p.clone(), pt.id.clone(), true); self.screen = Screen::Library; } }
                    if (if d.can_undo || undo.is_some() { ui.button("Play again") } else { primary(ui, &pal, "Play again") }).clicked() { self.screen = Screen::Library; self.launch(p.id); }
                    if ui.button("Start in Safe Mode").clicked() { self.open_safe_mode(p); }
                    if p.loader.kind != northstar_core::loaders::LoaderKind::Vanilla && ui.button("Review mods").clicked() { self.open_review(p.id); }
                    if ui.button("Open profile settings").clicked() { self.open_profile(p.id, Tab::Settings); }
                    if ui.button("Open mods").clicked() { self.open_profile(p.id, Tab::Mods); }
                }
            });
            if let Some((_, diff)) = p.as_ref().and_then(|p| self.rescue.get(&p.id)).filter(|v| v.state.failed && !d.can_undo).and_then(|v| v.undo()) {
                subheading(ui, "What going back does");
                for l in diff.iter().take(8) { ui.add(egui::Label::new(format!("• {l}")).wrap()); }
                if diff.len() > 8 { ui.label(muted(&pal, format!("and {} more", diff.len() - 8))); }
                ui.add(egui::Label::new(muted(&pal, "Mod configs go back too. Worlds stay as they are. The current state becomes a restore point, so you can return to it on the Rescue tab.")).wrap());
            }
            subheading(ui, "From the log");
            ui.label(muted(&pal, "Tokens, email and IP addresses and your Windows user name are removed from this excerpt. Nothing was sent anywhere."));
            log_box(ui, "crash-excerpt", &d.excerpt, 300.0);
            ui.horizontal(|ui| {
                if ui.button("Copy excerpt").clicked() { ui.ctx().copy_text(d.excerpt.clone()); self.toast(true, "Copied without personal details"); }
                if let Some(f) = &d.log {
                    if ui.button("Copy full log").on_hover_text("Also with personal details removed").clicked() { match crash::read_tail(f, 1 << 20) { Ok(t) => { ui.ctx().copy_text(t); self.toast(true, "Copied without personal details") } Err(e) => self.toast(false, e.to_string()) } }
                    if ui.button("Open original in Notepad").on_hover_text("The original may contain personal details. Check it before sharing.").clicked() { open_text(f); }
                }
            });
            subheading(ui, "Report");
            ui.add(egui::Label::new(muted(&pal, "A text file for someone who helps you. Read it before you share it: names of mods and folders stay in, recognised personal details are removed.")).wrap());
            if self.crash_report.is_none() { self.crash_report = Some(d.report(p.as_ref())); }
            let text = self.crash_report.clone().unwrap_or_default();
            egui::CollapsingHeader::new("Read the whole report").show(ui, |ui| log_box(ui, "crash-report", &text, 320.0));
            if ui.button("Save report").clicked() { self.be.pick(Pick::SaveReport, String::new()); }
        });
    }
    pub(crate) fn show_monitor(&self, ui: &mut Ui, id: Uuid) {
        let (pal, Some(m)) = (self.pal, self.running.get(&id)) else { return };
        if !self.settings.show_monitor || m.memory == 0 { return; }
        card(&pal).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("While you play").font(theme::strong(15.0)));
            ui.label(muted(&pal, "Measured by Windows from outside the game. Minecraft shows frames per second on its F3 screen."));
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 70.0), Sense::hover());
            let top = (*m.history.iter().max().unwrap_or(&1)).max(1) as f32 * 1.15;
            let pts: Vec<_> = m.history.iter().enumerate().map(|(i, v)| egui::pos2(r.right() - (m.history.len() - 1 - i) as f32 * r.width() / 119.0, r.bottom() - *v as f32 / top * r.height())).collect();
            ui.painter().hline(r.x_range(), r.bottom(), egui::Stroke::new(1.0, pal.line));
            ui.painter().line(pts, egui::Stroke::new(2.0, pal.ice));
            let t = format!("Memory {:.2} GB, processor {:.0}%", m.memory as f32 / 1024.0, m.cpu);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Image, true, format!("Memory over the last three minutes. {t}")));
            ui.label(t);
        });
        ui.add_space(8.0);
    }
}

pub fn log_box(ui: &mut Ui, id: &str, text: &str, height: f32) {
    egui::Frame::new().fill(ui.visuals().extreme_bg_color).corner_radius(8).inner_margin(12).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let lines: Vec<&str> = text.lines().collect();
        let h = ui.text_style_height(&egui::TextStyle::Monospace);
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::both().id_salt(id).max_height(height).auto_shrink([false, true]).show_rows(ui, h, lines.len().max(1), |ui, rows| {
            for i in rows { ui.add(egui::Label::new(RichText::new(*lines.get(i).unwrap_or(&"(empty)")).monospace()).extend()); }
        });
    });
}
