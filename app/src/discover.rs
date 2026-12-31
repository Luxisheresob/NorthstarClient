//! Discover: two separate sources, filtered for the profile you are shopping for.
use crate::backend::{Curated, Msg};
use crate::widgets::*;
use crate::{App, Load, page, theme};
use egui::{Align, ComboBox, Layout, RichText, Sense, TextEdit, Ui, vec2};
use northstar_core::content::{ContentKind, Provider};
use northstar_core::curated::{self, Entry};
use northstar_core::loaders::LoaderKind;
use northstar_core::modrinth::{DepKind, Choice, Env, Hit, PAGE, Project, Query, Request, SearchPage, Sort, Target, Version, main_file, plain, side_label};
use northstar_core::profile::Profile;
use std::time::{Duration, Instant};

const CATEGORIES: [(&str, &str); 12] = [("optimization", "Optimization"), ("utility", "Utility"), ("library", "Library"), ("decoration", "Decoration"), ("adventure", "Adventure"), ("technology", "Technology"), ("magic", "Magic"), ("mobs", "Mobs"), ("storage", "Storage"), ("worldgen", "World generation"), ("social", "Social"), ("equipment", "Equipment")];
const PACK_CATEGORIES: [(&str, &str); 8] = [("simplistic", "Simplistic"), ("realistic", "Realistic"), ("themed", "Themed"), ("vanilla-like", "Vanilla-like"), ("tweaks", "Tweaks"), ("utility", "Utility"), ("gui", "Interface"), ("audio", "Audio")];
const SHADER_CATEGORIES: [(&str, &str); 6] = [("fantasy", "Fantasy"), ("realistic", "Realistic"), ("semi-realistic", "Semi-realistic"), ("vanilla-like", "Vanilla-like"), ("low", "Low demands"), ("high", "High demands")];
const MODPACK_CATEGORIES: [(&str, &str); 8] = [("optimization", "Optimization"), ("adventure", "Adventure"), ("technology", "Technology"), ("magic", "Magic"), ("quests", "Quests"), ("multiplayer", "Multiplayer"), ("lightweight", "Lightweight"), ("kitchen-sink", "Bit of everything")];
fn categories(k: ContentKind) -> &'static [(&'static str, &'static str)] { match k { ContentKind::Mod => &CATEGORIES, ContentKind::ResourcePack => &PACK_CATEGORIES, ContentKind::Shader => &SHADER_CATEGORIES, ContentKind::Modpack => &MODPACK_CATEGORIES } }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Place { From(Provider), Curated }

struct Open { hit: Hit, from: Provider, target: Target, data: Load<(Project, Vec<Version>)>, version: Option<String>, /// Categories when it was opened from the curated list.
    listed: Option<Listed> }
/// What the curated list says about a project: its categories, and whether OneClient's settings menu comes with it.
#[derive(Clone)]
struct Listed { categories: String, menu: bool }
const MENU: &str = "Adds OneClient's settings menu";
const MENU_WHY: &str = "This mod can't run without OneConfig, the settings menu of OneClient, so both are installed together.";

/// A ticked result. It stays ticked while the search, the page or the source changes.
#[derive(Clone)]
pub struct Ticked { pub key: String, pub kind: ContentKind, pub via: &'static str, pub choice: Choice, hit: Option<Hit> }
impl Ticked {
    fn hit(h: &Hit, kind: ContentKind, curated: bool) -> Self { Ticked { key: h.project_id.clone(), kind, via: if curated { "OneClient Curated" } else { "Modrinth" }, choice: Choice { title: h.title.clone(), project: Some(h.project_id.clone()) }, hit: Some(h.clone()) } }
    pub fn known(title: &str, id: &str) -> Self { Ticked { key: id.into(), kind: ContentKind::Mod, via: "Modrinth", choice: Choice { title: title.into(), project: Some(id.into()) }, hit: None } }
    fn entry(e: &Entry, kind: ContentKind) -> Self { Ticked { key: format!("list:{}", e.name), kind, via: "OneClient Curated", choice: Choice { title: e.name.clone(), project: None }, hit: None } }
}
/// Does the project name this Minecraft version and loader?
fn lists(h: &Hit, t: &Target) -> bool { h.versions.contains(&t.game) && (t.kind == ContentKind::ResourcePack || h.categories.iter().any(|c| t.tags().contains(&c.as_str()))) }

pub struct Discover {
    pub seq: u64,
    pub picked: Vec<Ticked>,
    /// "Select all visible" was pressed; the list below does it while it draws.
    take_all: bool,
    pub place: Place,
    text: String,
    kind: ContentKind,
    env: Env,
    category: Option<String>,
    sort: Sort,
    only_compatible: bool,
    offset: u32,
    sent: Option<Query>,
    sent_seq: u64,
    typed: Option<Instant>,
    results: Load<SearchPage>,
    open: Option<Open>,
    pub curated: Option<(String, Load<Curated>)>,
}
impl Default for Discover {
    fn default() -> Self { Discover { seq: 0, picked: vec![], take_all: false, place: Place::From(Provider::Modrinth), text: String::new(), kind: ContentKind::Mod, env: Env::Any, category: None, sort: Sort::Relevance, only_compatible: true, offset: 0, sent: None, sent_seq: 0, typed: None, results: Load::Idle, open: None, curated: None } }
}
impl Discover {
    /// Failed searches are tried again when the page is opened.
    pub fn ensure(&mut self) { if matches!(self.results, Load::Failed(_)) { self.sent = None; } }
    fn tick(&mut self, t: Ticked, on: bool) {
        let at = self.picked.iter().position(|x| x.key == t.key && x.kind == t.kind);
        match (at, on) { (None, true) => self.picked.push(t), (Some(i), false) => { self.picked.remove(i); } _ => {} }
    }
    fn ticked(&self, kind: ContentKind, key: &str) -> bool { self.picked.iter().any(|x| x.kind == kind && x.key == key) }
    /// A finished or cancelled batch is no longer selected. What was ticked meanwhile stays.
    pub fn batch_over(&mut self, keys: &[String]) { self.picked.retain(|x| !keys.contains(&x.key)); }    pub fn show(&mut self, kind: ContentKind) { if self.kind != kind { self.kind = kind; self.category = None; self.offset = 0; self.open = None; } }
    fn go(&mut self, p: Place) { if self.place != p { self.place = p; self.offset = 0; self.category = None; self.open = None; if p == Place::Curated && self.kind == ContentKind::Modpack { self.kind = ContentKind::Mod; } } }
    pub fn receive(&mut self, m: Msg) {
        match m {
            Msg::Search(s, r) if s == self.sent_seq => self.results = Load::from(r),
            Msg::Project(id, r) => if let Some(o) = &mut self.open { if o.hit.project_id == id { o.data = Load::from(r); } },
            Msg::Curated(g, r) => if let Some((game, l)) = &mut self.curated { if *game == g { *l = Load::from(r); } },
            _ => {}
        }
    }
}

impl App {
    pub(crate) fn discover_view(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let Some(p) = self.selected().cloned() else {
            heading(ui, "Discover");
            if empty(ui, &pal, "Create a profile first", "NorthstarClient shows what fits the Minecraft version and loader of a profile.", Some("New profile")) { self.new_profile(); }
            return;
        };
        ui.horizontal(|ui| {
            heading(ui, "Discover");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ComboBox::from_id_salt("for").selected_text(format!("{} ({}, {})", p.name.chars().take(20).collect::<String>(), p.game_version, p.loader.kind.name())).width(270.0).show_ui(ui, |ui| for q in self.profiles.clone() {
                    if ui.selectable_label(q.id == p.id, format!("{} · {} · {}", q.name, q.game_version, q.loader.label())).clicked() { self.select(q.id); self.discover.offset = 0; self.discover.open = None; }
                }).response.accessible_name("Profile to install into");
                ui.label(muted(&pal, "For profile"));
            });
        });
        let place = self.discover.place;
        // The source is the first choice, because everything below depends on it.
        ui.horizontal_wrapped(|ui| {
            for (x, t, about) in [(Place::From(Provider::Modrinth), "Modrinth", "Open platform for mods and packs"), (Place::Curated, "OneClient Curated", "Community list, installed from Modrinth")] {
                if ui.add(egui::Button::selectable(place == x, RichText::new(t).font(theme::strong(15.0))).frame_when_inactive(true).min_size(vec2(120.0, 34.0))).on_hover_text(about).clicked() { self.discover.go(x); }
            }
        });
        ui.add_space(2.0);
        let privacy = self.settings.privacy.clone();
        match place {
            Place::From(Provider::Modrinth) if !privacy.modrinth => {
                if empty(ui, &pal, "The catalogue is switched off", "NorthstarClient does not contact Modrinth while this is off in your privacy settings. Installed mods keep working.", Some("Switch on Modrinth")) { self.settings.privacy.modrinth = true; self.save_settings(); }
                return;
            }
            Place::Curated if !privacy.curated => {
                if empty(ui, &pal, "The curated list is switched off", "NorthstarClient does not fetch the OneClient list from GitHub while this is off in your privacy settings.", Some("Switch on the curated list")) { self.settings.privacy.curated = true; self.save_settings(); }
                return;
            }
            _ => {}
        }
        ui.horizontal_wrapped(|ui| {
            for (k, t) in [(ContentKind::Mod, "Mods"), (ContentKind::ResourcePack, "Resource packs"), (ContentKind::Shader, "Shaders"), (ContentKind::Modpack, "Modpacks")] {
                if k == ContentKind::Modpack && place == Place::Curated { continue; }
                if tab(ui, &pal, self.discover.kind == k, t).clicked() { self.discover.show(k); }
            }
        });
        ui.add_space(2.0);
        let listed = self.curated_categories();
        ui.horizontal_wrapped(|ui| {
            let focus = self.wants_focus();
            let d = &mut self.discover;
            let r = ui.add(TextEdit::singleline(&mut d.text).desired_width(250.0).hint_text("Search by name or topic").char_limit(100)).accessible_name("Search the catalogue");
            if focus { r.request_focus(); }
            if r.changed() { d.typed = Some(Instant::now()); d.offset = 0; }
            let before = (d.category.clone(), d.sort, d.only_compatible, d.env);
            match place {
                Place::Curated => if !listed.is_empty() { ComboBox::from_id_salt("listed").selected_text(d.category.as_deref().unwrap_or("All categories")).width(150.0).show_ui(ui, |ui| { ui.selectable_value(&mut d.category, None, "All categories"); for c in &listed { ui.selectable_value(&mut d.category, Some(c.clone()), c); } }).response.accessible_name("Category"); },
                Place::From(from) => {
                    if from == Provider::Modrinth {
                        let cats = categories(d.kind);
                        ComboBox::from_id_salt("category").selected_text(d.category.as_ref().and_then(|c| cats.iter().find(|x| x.0 == c)).map(|x| x.1).unwrap_or("All categories")).width(140.0).show_ui(ui, |ui| { ui.selectable_value(&mut d.category, None, "All categories"); for (k, t) in cats { ui.selectable_value(&mut d.category, Some(k.to_string()), *t); } }).response.accessible_name("Category");
                        if d.kind == ContentKind::Mod { ComboBox::from_id_salt("env").selected_text(d.env.label()).width(140.0).show_ui(ui, |ui| for e in Env::ALL { ui.selectable_value(&mut d.env, e, e.label()); }).response.accessible_name("Environment").on_hover_text("Where the mod has to be installed, as stated by its author"); }
                    }
                    ComboBox::from_id_salt("sort").selected_text(d.sort.label()).width(140.0).show_ui(ui, |ui| for s in Sort::ALL { ui.selectable_value(&mut d.sort, s, s.label()); }).response.accessible_name("Sort by");
                    ui.checkbox(&mut d.only_compatible, "Only compatible").on_hover_text("Hide projects that don't list this profile's Minecraft version and loader");
                }
            }
            if before != (d.category.clone(), d.sort, d.only_compatible, d.env) { d.offset = 0; }
        });
        ui.add_space(6.0);
        let kind = self.discover.kind;
        if kind == ContentKind::Mod && p.loader.kind == LoaderKind::Vanilla {
            if empty(ui, &pal, "This profile has no mod loader", "Mods need Fabric or Quilt. Add one to this profile, or choose another profile above. Resource packs work without a loader.", Some("Add a loader")) { self.open_profile(p.id, crate::Tab::Settings); }
            return;
        }
        // A modpack becomes a profile of its own, so the loader of the current one does not limit the choice.
        let loader = if kind == ContentKind::Modpack && p.loader.kind == LoaderKind::Vanilla { LoaderKind::Fabric } else { p.loader.kind };
        let t = Target { kind, game: p.game_version.clone(), loader };
        if let Place::From(from) = place { self.run_search(ui, from, &t); }
        if self.discover.open.is_none() || ui.available_width() > 860.0 { self.pick_bar(ui, &p, &t); }
        let side = ui.available_width() > 860.0 && self.discover.open.is_some();
        let left = |a: &mut App, ui: &mut Ui| match place { Place::Curated => a.curated_list(ui, &p, &t), Place::From(f) => a.results(ui, f, &t) };
        if side {
            let all = ui.available_rect_before_wrap();
            let (a, b) = all.split_left_right_at_fraction(0.48);
            ui.scope_builder(egui::UiBuilder::new().max_rect(a).id_salt("left"), |ui| left(self, ui));
            ui.scope_builder(egui::UiBuilder::new().max_rect(b.with_min_x(b.left() + 12.0)).id_salt("right"), |ui| self.project_page(ui, &p, false));
        } else if self.discover.open.is_some() { self.project_page(ui, &p, true); } else { left(self, ui); }
        self.discover.take_all = false;
    }

    /// What is ticked, where it came from, and what can be done with it.
    fn pick_bar(&mut self, ui: &mut Ui, p: &Profile, t: &Target) {
        if t.kind == ContentKind::Modpack { return; }
        let pal = self.pal;
        let mine: Vec<Ticked> = self.discover.picked.iter().filter(|x| x.kind == t.kind).cloned().collect();
        let others = self.discover.picked.len() - mine.len();
        let ready = mine.iter().filter(|x| x.hit.as_ref().is_some_and(|h| lists(h, t) && !self.items(p.id).iter().any(|i| i.is_from(Provider::Modrinth, &h.project_id)))).count();
        ui.horizontal_wrapped(|ui| {
            let from: Vec<String> = ["Modrinth", "OneClient Curated"].iter().filter_map(|s| { let n = mine.iter().filter(|x| x.via == *s).count(); (n > 0).then(|| format!("{n} from {s}")) }).collect();
            count_label(ui, &pal, mine.len(), &if mine.is_empty() { "Tick boxes to select several".into() } else { format!("{} selected: {}", mine.len(), from.join(", ")) });
            if ui.button("Select all visible").clicked() { self.discover.take_all = true; }
            if !mine.is_empty() {
                let show = ui.button("Show selected");
                egui::Popup::menu(&show).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                    ui.set_min_width(330.0);
                    egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| for x in &mine {
                        ui.horizontal(|ui| {
                            let mut on = true;
                            if ui.checkbox(&mut on, format!("{} · {}", x.choice.title.chars().take(40).collect::<String>(), x.via)).changed() { self.discover.tick(x.clone(), false); }
                        });
                    });
                });
                let busy = self.job_for(p.id).is_some();
                if primary_if(ui, &pal, ready > 0 && !busy, "Download selected").on_disabled_hover_text(if busy { "Wait until the current task for this profile has finished" } else { "None of the selected items can be installed into this profile" }).clicked() { self.open_batch(p.id, t.kind, mine.clone()); }
            }
            if !mine.is_empty() || others > 0 { if ui.button("Clear selection").clicked() { self.discover.picked.clear(); } }
            if ready < mine.len() { ui.label(RichText::new(format!("{} need attention", mine.len() - ready)).color(pal.warn)).on_hover_text("Already installed, not listed for this profile, or not on Modrinth. The next step explains each one."); }
            if others > 0 { ui.label(muted(&pal, format!("{others} more of another type"))); }
        });
        ui.add_space(4.0);
    }
    /// The box on one card, also honouring "Select all visible".
    fn tick_box(&mut self, ui: &mut Ui, card: egui::Rect, x: Ticked) {
        if x.kind == ContentKind::Modpack { return; }
        let on = self.discover.ticked(x.kind, &x.key);
        if corner_tick(ui, card, on, &format!("Select {}", x.choice.title)) { self.discover.tick(x, !on); }
    }
    fn run_search(&mut self, ui: &Ui, from: Provider, t: &Target) {
        let d = &mut self.discover;
        let env = if t.kind == ContentKind::Mod && from == Provider::Modrinth { d.env } else { Env::Any };
        let q = Query { from, env, text: d.text.clone(), target: t.clone(), category: d.category.clone(), sort: d.sort, only_compatible: d.only_compatible, offset: d.offset };
        // Wait for a pause in typing instead of searching on every letter.
        let quiet = d.typed.is_none_or(|t| t.elapsed() > Duration::from_millis(350));
        if d.sent.as_ref() != Some(&q) {
            if quiet { d.seq += 1; d.sent_seq = d.seq; d.sent = Some(q.clone()); d.results = Load::Busy; self.be.search(d.sent_seq, q); } else { ui.ctx().request_repaint_after(Duration::from_millis(120)); }
        }
    }

    fn results(&mut self, ui: &mut Ui, from: Provider, t: &Target) {
        let pal = self.pal;
        let name = from.name();
        let (hits, total, offset) = match &self.discover.results {
            Load::Ready(r) => (r.hits.clone(), r.total_hits, r.offset),
            Load::Failed(e) => { let (a, b) = (e.to_string(), e.hint()); if empty(ui, &pal, &format!("{name} did not answer"), &format!("{a}. {b}"), Some("Try again")) { self.discover.sent = None; } return; }
            _ => { ui.horizontal(|ui| { ui.spinner(); ui.label(format!("Searching {name}")); }); return; }
        };
        if hits.is_empty() { empty(ui, &pal, "No matches", &format!("Nothing on {name} fits these filters for {}. Try fewer words or another category.", t.label()), None); return; }
        page(ui, "results", |ui| {
            ui.label(muted(&pal, format!("{} results on {name}", count(total as u64))));
            if self.discover.take_all && t.kind != ContentKind::Modpack { for h in &hits { self.discover.tick(Ticked::hit(h, t.kind, false), true); } }
            for h in &hits { self.hit(ui, h, from, t, None); }
            ui.horizontal(|ui| {
                if ui.add_enabled(offset > 0, egui::Button::new("Previous")).clicked() { self.discover.offset = offset.saturating_sub(PAGE); }
                ui.label(muted(&pal, format!("Page {} of {}", offset / PAGE + 1, total.div_ceil(PAGE).max(1))));
                if ui.add_enabled(offset + PAGE < total, egui::Button::new("Next")).clicked() { self.discover.offset = offset + PAGE; }
            });
        });
    }

    /// What is known about a project for the selected profile, in words that don't promise too much.
    fn state_of(&self, h: &Hit, from: Provider, t: &Target) -> (String, egui::Color32, &'static str) {
        let pal = self.pal;
        let id = self.selected().map(|p| p.id);
        if let Some(i) = id.and_then(|id| self.items(id).iter().find(|i| i.is_from(from, &h.project_id))) {
            if self.details.id == id && matches!(&self.details.updates, Some(Ok(u)) if u.new.contains_key(&i.id)) { return ("Update available".into(), pal.star, "A newer version for this profile exists"); }
            return if i.enabled { ("Installed".into(), pal.good, "In this profile and switched on") } else { ("Installed, off".into(), pal.muted, "In this profile, but switched off") };
        }
        if lists(h, t) { (format!("Lists {}", t.game), pal.ice, "The project names this Minecraft version and loader. NorthstarClient looks for a matching file before it installs anything.") }
        else { (format!("Not for {}", t.label()), pal.warn, "The project does not list this Minecraft version and loader") }
    }

    fn hit(&mut self, ui: &mut Ui, h: &Hit, from: Provider, t: &Target, listed: Option<&Listed>) {
        let pal = self.pal;
        let ticked = self.discover.ticked(t.kind, &h.project_id);
        let on = ticked || self.discover.open.as_ref().is_some_and(|o| o.hit.project_id == h.project_id);
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 96.0), Sense::click());
        if !ui.is_rect_visible(r) { return; }
        let (state, color, why) = self.state_of(h, from, t);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::accesskit::Role::ListItem, true, on, format!("{} by {}. {state}. On {}. {}{}{}", h.title, h.author, from.name(), h.description, if listed.is_some_and(|l| l.menu) { format!(" {MENU}.") } else { String::new() }, if ticked { " Selected." } else { "" })));
        let st = if resp.has_focus() { egui::Stroke::new(2.0, pal.star) } else { egui::Stroke::new(1.0, if on { pal.star.gamma_multiply(0.7) } else { pal.line.gamma_multiply(if pal.high_contrast { 1.0 } else { 0.5 }) }) };
        ui.painter().rect(r, 8, if resp.hovered() { pal.raised.gamma_multiply(0.7) } else if ticked { pal.raised.gamma_multiply(0.45) } else { pal.panel }, st, egui::StrokeKind::Inside);
        let ir = egui::Rect::from_min_size(r.min + vec2(14.0, 16.0), vec2(64.0, 64.0));
        self.project_icon(ui, ir, h.icon_url.as_deref(), &h.title);
        let inner = egui::Rect::from_min_max(r.min + vec2(92.0, 10.0), r.max - vec2(if t.kind == ContentKind::Modpack { 12.0 } else { 46.0 }, 6.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
            ui.set_clip_rect(inner.intersect(ui.clip_rect()));
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.spacing_mut().interact_size.y = 20.0;
            ui.horizontal(|ui| {
                ui.add(egui::Label::new(RichText::new(&h.title).font(theme::strong(16.0))).truncate().selectable(false).sense(Sense::hover()));
                let by = h.organization.as_ref().unwrap_or(&h.author);
                if !by.is_empty() { ui.add(egui::Label::new(muted(&pal, format!("by {by}"))).truncate().selectable(false).sense(Sense::hover())); }
            });
            ui.add(egui::Label::new(muted(&pal, &h.description)).truncate().selectable(false).sense(Sense::hover()));
            ui.horizontal(|ui| {
                badge(ui, &state, color).on_hover_text(why);
                if listed.is_some_and(|l| l.menu) { badge(ui, MENU, pal.warn).on_hover_text(MENU_WHY); }
                let mut more = vec![from.name().to_owned()];
                if let Some(l) = listed { more.push(l.categories.clone()); }
                if t.kind == ContentKind::Mod && from == Provider::Modrinth { more.push(side_label(&h.client_side, &h.server_side).into()); }
                more.push(format!("{} downloads", count(h.downloads)));
                if !h.license.is_empty() { more.push(h.license.trim_start_matches("LicenseRef-").into()); }
                ui.add(egui::Label::new(muted(&pal, more.join(" · ")).text_style(egui::TextStyle::Small)).truncate().selectable(false).sense(Sense::hover()));
            });
        });
        ui.advance_cursor_after_rect(r);
        self.tick_box(ui, r, Ticked::hit(h, t.kind, listed.is_some()));
        if resp.clicked() { self.open_project(h.clone(), from, t.clone(), listed.cloned()); }
    }
    fn open_project(&mut self, hit: Hit, from: Provider, target: Target, listed: Option<Listed>) {
        self.be.load_project(hit.project_id.clone(), target.clone());
        self.discover.open = Some(Open { hit, from, target, data: Load::Busy, version: None, listed });
    }

    /// The project's image, or its first letter while loading or when images are switched off.
    fn project_icon(&mut self, ui: &Ui, r: egui::Rect, url: Option<&str>, title: &str) {
        let tex = url.and_then(|u| self.image(u));
        ui.painter().rect_filled(r, 8, self.pal.raised);
        match tex {
            Some(t) => egui::Image::new(&t).corner_radius(8).paint_at(ui, r),
            None => {
                if !self.pal.high_contrast { crate::scene::show(ui, r, 8, crate::scene::seed(title), crate::scene::Kind::Sky); }
                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, title.chars().next().unwrap_or('?').to_uppercase(), theme::strong(r.height() * 0.45), self.pal.text);
            }
        }
    }

    // ---- OneClient Curated ----
    fn curated_categories(&self) -> Vec<String> {
        let Some((_, Load::Ready(c))) = &self.discover.curated else { return vec![] };
        let mut v: Vec<String> = c.list.entries.iter().filter(|e| !e.hidden && e.kind == self.discover.kind).flat_map(|e| e.categories.clone()).collect();
        v.sort();
        v.dedup();
        v
    }
    fn list_link(ui: &mut Ui) { ui.hyperlink_to("The public list on GitHub", curated::REPO_URL); }
    fn curated_list(&mut self, ui: &mut Ui, p: &Profile, t: &Target) {
        let pal = self.pal;
        if self.discover.curated.as_ref().is_none_or(|c| c.0 != t.game) { self.discover.curated = Some((t.game.clone(), Load::Busy)); self.be.load_curated(t.game.clone(), false); }
        let about = "A community-curated collection associated with OneClient. NorthstarClient is not affiliated with or endorsed by Polyfrost or OneClient.";
        let (rows, plain, libs, note) = match &self.discover.curated.as_ref().unwrap().1 {
            Load::Failed(e) => {
                let s = format!("{e}. {}", e.hint());
                page(ui, "curated-failed", |ui| { ui.label(muted(&pal, about)); if empty(ui, &pal, "The curated list can't be read right now", &s, Some("Try again")) { self.discover.curated = None; } Self::list_link(ui); });
                return;
            }
            Load::Ready(c) if c.list.entries.is_empty() => {
                let s = format!("The public list has nothing for Minecraft {}. It covers {} with Fabric.", t.game, c.list.games.join(", "));
                page(ui, "curated-none", |ui| { ui.label(muted(&pal, about)); empty(ui, &pal, "Not part of the list", &s, None); Self::list_link(ui); });
                return;
            }
            Load::Ready(c) => {
                let q = self.discover.text.trim().to_lowercase();
                let cat = self.discover.category.clone();
                let mine = c.list.entries.iter().filter(|e| !e.hidden && e.kind == t.kind && cat.as_ref().is_none_or(|x| e.categories.contains(x)));
                let mut rows: Vec<(Hit, Listed)> = vec![];
                let mut plain: Vec<Entry> = vec![];
                for e in mine {
                    let pr = e.modrinth.as_ref().and_then(|id| c.projects.get(id));
                    let text = format!("{} {} {} {}", e.name, e.description.as_deref().unwrap_or(""), e.authors.as_deref().unwrap_or(""), pr.map(|p| format!("{} {} {}", p.title, p.description, p.author)).unwrap_or_default()).to_lowercase();
                    if !q.split_whitespace().all(|w| text.contains(w)) { continue; }
                    match pr { Some(p) => rows.push((as_hit(p), Listed { categories: e.categories.join(", "), menu: e.menu })), None => plain.push(e.clone()) }
                }
                let when = format!("List refreshed {}, last changed by its maintainers on {}", ago(c.list.refreshed), c.list.changed);
                let mut warn: Vec<String> = c.list.stale.iter().map(|s| format!("This is an older copy, because the list could not be refreshed. {s}")).collect();
                warn.extend(c.note.iter().map(|n| format!("Project details from Modrinth are missing. {n}")));
                (rows, plain, c.list.entries.iter().filter(|e| e.hidden).count(), (when, warn))
            }
            _ => { ui.label(muted(&pal, about)); ui.horizontal(|ui| { ui.spinner(); ui.label("Reading the public list"); }); return; }
        };
        page(ui, "curated", |ui| {
            ui.add(egui::Label::new(muted(&pal, about)).wrap());
            ui.horizontal_wrapped(|ui| {
                ui.label(muted(&pal, note.0));
                if ui.button("Refresh").clicked() { self.discover.curated = Some((t.game.clone(), Load::Busy)); self.be.load_curated(t.game.clone(), true); }
            });
            Self::list_link(ui);
            let menus = rows.iter().filter(|r| r.1.menu).count();
            if menus > 0 { ui.add(egui::Label::new(muted(&pal, format!("{menus} of these are marked “{MENU}”. “Select all visible” leaves them out, so tick the ones you want."))).wrap()); }
            for w in &note.1 { notice(ui, &pal, Icon::Warning, pal.warn, w); }
            if p.loader.kind != LoaderKind::Fabric && t.kind == ContentKind::Mod { notice(ui, &pal, Icon::Warning, pal.warn, "The list is made for Fabric. NorthstarClient offers only files that fit this profile's loader."); }
            if rows.is_empty() && plain.is_empty() { empty(ui, &pal, "No matches", "Nothing in the list fits your search.", None); }
            if self.discover.take_all { for (h, _) in rows.iter().filter(|r| !r.1.menu) { self.discover.tick(Ticked::hit(h, t.kind, true), true); } for e in &plain { self.discover.tick(Ticked::entry(e, t.kind), true); } }
            for (h, c) in &rows { self.hit(ui, h, Provider::Modrinth, t, Some(c)); }
            for e in &plain {
                let x = Ticked::entry(e, t.kind);
                let mut frame = card(&pal);
                if self.discover.ticked(t.kind, &x.key) { frame = frame.stroke(egui::Stroke::new(1.0, pal.star.gamma_multiply(0.7))); }
                let r = frame.show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(&e.name).font(theme::strong(16.0)));
                    if let Some(a) = &e.authors { ui.label(muted(&pal, format!("by {a}"))); }
                    if let Some(d) = &e.description { ui.add(egui::Label::new(d).wrap()); }
                    ui.label(muted(&pal, if e.modrinth.is_some() { "NorthstarClient could not read this project on Modrinth." } else { "The list names no Modrinth project for it, so NorthstarClient can't install it. Its author offers it here:" }));
                    if let Some(u) = e.page() { if ui.button("Open official source").accessible_name(format!("Open official source of {}", e.name)).on_hover_text(&u).clicked() { ui.ctx().open_url(egui::OpenUrl::new_tab(u)); } }
                }).response.rect;
                self.tick_box(ui, r, x);
            }
            if libs > 0 { ui.label(muted(&pal, format!("{libs} more entries are marked as hidden, mostly libraries. NorthstarClient adds the ones a mod needs when you install it."))); }
        });
    }

    fn project_page(&mut self, ui: &mut Ui, p: &Profile, alone: bool) {
        let pal = self.pal;
        let Some(o) = &self.discover.open else { return };
        let (h, from, t, listed) = (o.hit.clone(), o.from, o.target.clone(), o.listed.clone());
        let mut close = false;
        page(ui, "project", |ui| {
            if ui.button(if alone { "Back to results" } else { "Close" }).clicked() { close = true; }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(72.0, 72.0), Sense::hover());
                self.project_icon(ui, r, h.icon_url.as_deref(), &h.title);
                ui.vertical(|ui| { heading(ui, &h.title); ui.label(muted(&pal, format!("by {} · {} downloads", h.organization.as_ref().map(|o| if *o == h.author { o.clone() } else { format!("{o} ({})", h.author) }).unwrap_or(h.author.clone()), count(h.downloads)))); });
            });
            ui.horizontal_wrapped(|ui| { badge(ui, from.name(), pal.text); if let Some(l) = &listed { badge(ui, &format!("OneClient Curated: {}", l.categories), pal.muted); } });
            if listed.as_ref().is_some_and(|l| l.menu) { notice(ui, &pal, Icon::Warning, pal.warn, &format!("{MENU}. {MENU_WHY}")); }
            ui.add_space(4.0);
            ui.add(egui::Label::new(&h.description).wrap());
            ui.add_space(6.0);
            let (proj, versions) = match &self.discover.open.as_ref().unwrap().data {
                Load::Ready((a, b)) => (a.clone(), b.clone()),
                Load::Failed(e) => {
                    let gone = matches!(e, northstar_core::Error::Http { status: 404, .. });
                    let s = if gone { format!("This project is no longer on {}. It may have been removed or renamed.", from.name()) } else { format!("{e}. {}", e.hint()) };
                    notice(ui, &pal, Icon::Warning, pal.bad, &s);
                    if !gone && ui.button("Try again").clicked() { self.open_project(h.clone(), from, t.clone(), listed.clone()); }
                    return;
                }
                _ => { ui.horizontal(|ui| { ui.spinner(); ui.label("Loading versions"); }); return; }
            };
            let official = proj.page(t.kind);
            let best = northstar_core::modrinth::best(&versions, &t).cloned();
            let chosen_id = self.discover.open.as_ref().unwrap().version.clone();
            let chosen = chosen_id.as_ref().and_then(|id| versions.iter().find(|v| &v.id == id)).cloned().or(best.clone());
            match &chosen {
                None => notice(ui, &pal, Icon::Warning, pal.warn, &format!("There is no version for {}. NorthstarClient won't install one that doesn't fit.", t.label())),
                Some(v) => {
                    let installed = self.items(p.id).iter().find(|i| i.is_from(from, &proj.id)).map(|i| i.version.clone());
                    let file = main_file(from, v, t.kind);
                    ui.horizontal_wrapped(|ui| {
                        let l = ui.label("Version");
                        let mut pick = v.id.clone();
                        ComboBox::from_id_salt("project-version").selected_text(v.version_number.chars().take(34).collect::<String>()).width(220.0).height(300.0).show_ui(ui, |ui| for x in &versions { let tag = if best.as_ref().is_some_and(|b| b.id == x.id) { " (recommended)" } else if x.version_type != "release" { " (test version)" } else { "" }; ui.selectable_value(&mut pick, x.id.clone(), format!("{}{tag}", x.version_number)); }).response.labelled_by(l.id);
                        if pick != v.id { self.discover.open.as_mut().unwrap().version = Some(pick); }
                        match t.kind {
                            ContentKind::Modpack => if primary_if(ui, &pal, file.is_ok(), "Review import").clicked() { self.be.fetch_pack(proj.title.clone(), v.clone()); },
                            _ => {
                                let same = installed.as_deref() == Some(&v.version_number);
                                if primary_if(ui, &pal, !same && file.is_ok(), if same { "Installed" } else if installed.is_some() { "Review change" } else { "Review install" }).clicked() { self.open_plan(p.id, from, t.kind, vec![Request { project: proj.id.clone(), version: Some(v.id.clone()) }]); }
                            }
                        }
                        if ui.button(format!("Open on {}", from.name())).on_hover_text(&official).clicked() { ui.ctx().open_url(egui::OpenUrl::new_tab(&official)); }
                    });
                    if t.kind == ContentKind::Modpack { ui.label(muted(&pal, "A modpack becomes a new profile. You see its contents before anything is installed.")); }
                    if let Err(e) = &file { notice(ui, &pal, Icon::Warning, pal.warn, &format!("This file can't be installed from here: {e}.")); }
                }
            }
            ui.add_space(6.0);
            egui::Grid::new("facts").num_columns(2).spacing([20.0, 8.0]).show(ui, |ui| {
                let mut line = |k: &str, v: String| { ui.label(muted(&pal, k)); ui.add(egui::Label::new(v).wrap()); ui.end_row(); };
                if let Some(v) = &chosen {
                    if let Ok(f) = main_file(from, v, t.kind) { line("File", format!("{} ({})", f.filename, size(f.size))); }
                    line("Published", v.date_published.chars().take(10).collect());
                    let n = |k: DepKind| v.dependencies.iter().filter(|d| d.dependency_type == k).count();
                    if t.kind != ContentKind::Modpack { line("Needs", match (n(DepKind::Required), n(DepKind::Optional)) { (0, 0) => "Nothing else".into(), (a, 0) => format!("{a} other project{}", if a == 1 { "" } else { "s" }), (a, b) => format!("{a} required, {b} optional") }); }
                }
                line("Licence", if proj.license.name.is_empty() { proj.license.id.trim_start_matches("LicenseRef-").to_owned() } else { proj.license.name.clone() });
                if t.kind == ContentKind::Mod { line("Loaders", proj.loaders.join(", ")); if from == Provider::Modrinth { line("Runs on", side_label(&proj.client_side, &proj.server_side).into()); } }
                line("Minecraft", spans(&proj.game_versions));
            });
            ui.add_space(6.0);
            if let Some(v) = &chosen { self.changes(ui, v); }
            ui.horizontal_wrapped(|ui| {
                // Only ordinary web links are offered; they open in your browser.
                if let Some(u) = proj.source_url.as_ref().filter(|u| u.starts_with("https://")) { ui.hyperlink_to("Source code", u).on_hover_text(u); }
                if let Some(u) = proj.issues_url.as_ref().filter(|u| u.starts_with("https://")) { ui.hyperlink_to("Report a problem", u).on_hover_text(u); }
            });
            ui.add_space(6.0);
            ui.label(muted(&pal, match t.kind {
                ContentKind::Mod | ContentKind::Modpack => "Mods run as programs on your computer. Being listed on a known platform does not prove that one is safe.",
                ContentKind::ResourcePack => "Resource packs change how the game looks and sounds. They can't change server rules or game logic.",
                ContentKind::Shader => "Shader packs need the Iris mod in the profile, and a lot of graphics power.",
            }));
        });
        if close { self.discover.open = None; }
    }

    fn changes(&mut self, ui: &mut Ui, v: &Version) {
        let pal = self.pal;
        egui::CollapsingHeader::new("What changed in this version").id_salt(("changes", &v.id)).show(ui, |ui| {
            let text = v.changelog.as_deref().map(plain).unwrap_or_default();
            let cut: String = text.trim().chars().take(4000).collect();
            if cut.is_empty() { ui.label(muted(&pal, "The author published no notes.")); } else { ui.add(egui::Label::new(cut).wrap()); }
        });
    }
}

fn as_hit(p: &Project) -> Hit { Hit { project_id: p.id.clone(), slug: p.slug.clone(), title: p.title.clone(), description: p.description.clone(), author: p.author.clone(), categories: p.loaders.clone(), versions: p.game_versions.clone(), downloads: p.downloads, icon_url: p.icon_url.clone(), license: p.license.id.clone(), client_side: p.client_side.clone(), server_side: p.server_side.clone(), ..Default::default() } }

/// `1.21 to 1.21.4, 1.20.1` style summary of the newest releases.
fn spans(v: &[String]) -> String {
    let rel: Vec<_> = v.iter().filter(|x| x.chars().all(|c| c.is_ascii_digit() || c == '.')).collect();
    match rel.len() { 0 => "Snapshots only".into(), 1..=6 => rel.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "), n => format!("{} to {} ({n} versions)", rel[0], rel[n - 1]) }
}
