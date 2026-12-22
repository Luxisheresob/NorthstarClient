//! Performance: what slows a profile down, renderer, graphics options, memory and an optional benchmark, always for one chosen profile.
use crate::backend::Pick;
use crate::dialogs::{Dialog, memory_slider};
use crate::discover::Ticked;
use crate::widgets::*;
use crate::{App, Load, Tab, page, theme};
use egui::{Align, ComboBox, Layout, RichText, Sense, Ui, vec2};
use northstar_core::bench::{self, Run, Setup};
use northstar_core::content::ContentKind;
use northstar_core::gpu::Support;
use northstar_core::loaders::LoaderKind;
use northstar_core::options::{self, PRESETS, VIDEO};
use northstar_core::profile::Profile;
use northstar_core::renderer::{self, Check, GraphicsApi};
use northstar_core::settings::{AfterLaunch, default_memory_mb};
use northstar_core::speed::{self, Costly, State};
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Section { Speed, Renderer, Graphics, Memory, Benchmark }
pub struct View {
    pub section: Section,
    /// The profile, version and content state the check below belongs to.
    checked: Option<(Uuid, String, usize)>,
    pub vulkan: Load<Check>,
    memory: Option<(Uuid, u32)>,
    pub runs: Option<(Uuid, Vec<Run>, bool)>,
    asked: Option<Uuid>,
    setup: Setup,
    baseline: Option<Uuid>,
}
impl Default for View { fn default() -> Self { View { section: Section::Speed, checked: None, vulkan: Load::Idle, memory: None, runs: None, asked: None, setup: Setup { world: String::new(), render_distance: 12, window: (1280, 720), seconds: 60 }, baseline: None } } }
impl View { pub fn forget(&mut self, id: Uuid) { if self.checked.as_ref().is_some_and(|c| c.0 == id) { self.checked = None; } } }

impl App {
    pub(crate) fn performance_view(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let Some(p) = self.selected().cloned() else {
            heading(ui, "Performance");
            if empty(ui, &pal, "Create a profile first", "Renderer, graphics options and memory belong to a profile.", Some("New profile")) { self.new_profile(); }
            return;
        };
        ui.horizontal(|ui| {
            heading(ui, "Performance");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ComboBox::from_id_salt("performance-for").selected_text(format!("{} ({}, {})", p.name.chars().take(20).collect::<String>(), p.game_version, p.loader.kind.name())).width(270.0).show_ui(ui, |ui| for q in self.profiles.clone() { if ui.selectable_label(q.id == p.id, format!("{} · {} · {}", q.name, q.game_version, q.loader.label())).clicked() { self.select(q.id); } }).response.accessible_name("Profile");
                ui.label(muted(&pal, "For profile"));
            });
        });
        ui.horizontal_wrapped(|ui| for (s, t) in [(Section::Speed, "Speed"), (Section::Renderer, "Renderer"), (Section::Graphics, "Graphics"), (Section::Memory, "Memory and start"), (Section::Benchmark, "Benchmark")] { if tab(ui, &pal, self.performance.section == s, t).clicked() { self.performance.section = s; } });
        ui.add_space(6.0);
        page(ui, "performance", |ui| {
            if self.running.contains_key(&p.id) { notice(ui, &pal, Icon::Warning, pal.warn, "Minecraft is running with this profile. Close it before you change something here."); ui.add_space(4.0); }
            match self.performance.section {
                Section::Speed => self.perf_speed(ui, &p),
                Section::Renderer => self.perf_renderer(ui, &p),
                Section::Graphics => self.perf_graphics(ui, &p),
                Section::Memory => self.perf_memory(ui, &p),
                Section::Benchmark => self.perf_benchmark(ui, &p),
            }
        });
    }

    /// Start the checks for a profile unless their result is already here.
    pub(crate) fn need_vulkan(&mut self, p: &Profile) {
        let key = (p.id, format!("{} {}", p.game_version, p.loader.kind.name()), self.items(p.id).iter().filter(|i| i.enabled).count());
        if self.performance.checked.as_ref() != Some(&key) { self.performance.checked = Some(key); self.performance.vulkan = Load::Busy; self.be.check_vulkan(p.clone()); }
    }

    /// The things that matter most, each with one button.
    fn perf_speed(&mut self, ui: &mut Ui, p: &Profile) {
        let pal = self.pal;
        let running = self.running.contains_key(&p.id);
        let idle = !running && self.job_for(p.id).is_none();
        subheading(ui, "Speed mods");
        let found = speed::mods(p, self.items(p.id));
        let missing: Vec<_> = found.iter().filter(|m| m.1 == State::Missing).map(|m| Ticked::known(m.0.title, m.0.project)).collect();
        if found.is_empty() { ui.add(egui::Label::new("Speed mods need a mod loader, and this profile has none. Create a profile with Fabric to use them.").wrap()); }
        else if !matches!(self.content.get(&p.id), Some(Load::Ready(_))) { ui.spinner(); }
        else {
            for (m, s) in &found {
                let (good, text) = match s { State::On => (Some(true), "In this profile".to_owned()), State::Off => (None, "In this profile, but switched off".into()), State::NotWithVulkan => (None, "Does not run together with VulkanMod, which is on".into()), State::Missing => (Some(false), format!("Missing. {}", m.about)) };
                check_line(ui, &pal, good, m.title, &text);
            }
            ui.add_space(4.0);
            if !missing.is_empty() {
                if self.settings.privacy.modrinth {
                    let t = if missing.len() == 1 { "Add the missing mod".to_owned() } else { format!("Add the {} missing mods", missing.len()) };
                    if primary_if(ui, &pal, idle, &t).on_hover_text("Shows first what will be downloaded from Modrinth").clicked() { self.open_batch(p.id, ContentKind::Mod, missing); }
                } else { notice(ui, &pal, Icon::Warning, pal.warn, "Modrinth is switched off in Settings › Privacy, so these mods can't be downloaded."); }
            }
            if found.iter().any(|m| m.1 == State::Off) && ui.button("Open mods").clicked() { self.open_profile(p.id, Tab::Mods); }
        }
        subheading(ui, "Settings that cost a lot");
        let costly = speed::settings(p, &options::load(&self.be.paths, p), self.mod_count(p.id), northstar_core::sys::total_memory_mb());
        if costly.is_empty() { check_line(ui, &pal, Some(true), "Settings", "Nothing here is set unusually high"); }
        for c in costly {
            let (label, about, button) = match c {
                Costly::Simulation { now, to } => (format!("Simulation distance is {now}"), "Your own worlds keep mobs, crops and machines running that far away. This is hard work for the processor. What you see does not change. Farms that are far away stop while you are gone.", format!("Set to {to}")),
                Costly::View { now, to } => (format!("View distance is {now}"), "The strongest influence on the frame rate. You will see less far.", format!("Set to {to}")),
                Costly::Stars => ("See the stars is on".into(), "Your own worlds are shown up to 64 chunks away. That is beautiful, and heavy for the processor, the graphics card and the memory.", "Switch off".into()),
                Costly::Memory { now, to } => (format!("Memory limit is {:.0} GB", now as f32 / 1024.0), "This can be tight for so many mods, and Minecraft then stutters while it makes room.", format!("Set to {:.0} GB", to as f32 / 1024.0)),
            };
            if !row(ui, &pal, &label, about, |ui| ui.add_enabled(idle, egui::Button::new(&button)).accessible_name(format!("{button}. {label}")).clicked()) { continue; }
            match c {
                Costly::Simulation { to, .. } => self.change_options(p.clone(), &[("simulationDistance".into(), Some(to.to_string()))]),
                Costly::View { to, .. } => self.change_options(p.clone(), &[("renderDistance".into(), Some(to.to_string()))]),
                Costly::Stars => { let mut q = p.clone(); q.stars = false; self.store(q); }
                Costly::Memory { to, .. } => { let mut q = p.clone(); q.memory_mb = to; self.store(q); }
            }
        }
        ui.add_space(6.0);
        ui.add(egui::Label::new(muted(&pal, "How much faster it gets depends on your computer. The Benchmark tab can measure it.")).wrap());
    }

    fn perf_renderer(&mut self, ui: &mut Ui, p: &Profile) {
        let pal = self.pal;
        let idle = !self.running.contains_key(&p.id) && self.job_for(p.id).is_none();
        card(&pal).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(muted(&pal, "This profile draws with"));
            ui.label(RichText::new(self.renderer_of(p.id)).text_style(theme::title()));
            if let Some(t) = &p.renderer_trial {
                ui.add(egui::Label::new(muted(&pal, format!("{} was chosen {}. {}", t.renderer, ago(t.at), if t.proven { "It has run since then without a crash at the start." } else { "It has not completed a session yet. If the game crashes, you can go back from the crash page too." }))).wrap());
                if ui.add_enabled(idle, egui::Button::new("Go back to the previous renderer")).on_hover_text("Restores the mod list from before the change. Mods added since then move to the profile's backups.").clicked() { self.be.undo_renderer(p.clone()); }
            }
        });
        if renderer::has_graphics_api(&p.game_version) {
            subheading(ui, "Minecraft's own renderer");
            let now = renderer::graphics_api(&self.be.paths, p);
            let mut v = now;
            row(ui, &pal, "Graphics interface", "Minecraft 26.2 and newer can draw with OpenGL or Vulkan without any mod. Mods and shaders written for OpenGL may not work with Vulkan.", |ui| ui.add_enabled_ui(idle, |ui| ComboBox::from_id_salt("api").selected_text(now.label()).width(180.0).show_ui(ui, |ui| for a in GraphicsApi::ALL { ui.selectable_value(&mut v, a, a.label()); }).response.accessible_name("Graphics interface")));
            if v != now { self.be.set_graphics_api(p.clone(), v); }
        }
        subheading(ui, "VulkanMod (experimental)");
        ui.add(egui::Label::new("A Fabric mod by an independent author that replaces Minecraft's OpenGL renderer with Vulkan. It can make the game faster or slower, depending on your graphics card, its driver and your other mods. NorthstarClient makes no promise about frame rates.").wrap());
        ui.add(egui::Label::new(muted(&pal, "It needs a graphics card with Vulkan. Mods and shader packs that use OpenGL directly may fail. It is only ever installed into the profile you choose.")).wrap());
        ui.hyperlink_to("VulkanMod on Modrinth", "https://modrinth.com/mod/vulkanmod");
        ui.add_space(4.0);
        if renderer::vulkanmod(self.items(p.id)).is_some_and(|v| v.enabled) {
            ui.label(if p.renderer_trial.is_some() { "VulkanMod is on in this profile. Use the button above to go back." } else { "VulkanMod is on in this profile. Switch it off in the Mods list to use the standard renderer." });
            if p.renderer_trial.is_none() && ui.button("Open mods").clicked() { self.open_profile(p.id, Tab::Mods); }
            return;
        }
        if !self.settings.privacy.modrinth { notice(ui, &pal, Icon::Warning, pal.warn, "Modrinth is switched off in Settings › Privacy, so NorthstarClient can't look for a matching release."); return; }
        self.need_vulkan(p);
        let mut again = false;
        match &self.performance.vulkan {
            Load::Ready(c) => {
                let (good, text) = match &c.gpu { Support::Ready(t) => (Some(true), t.clone()), Support::Missing(t) => (Some(false), t.clone()), Support::Unknown(t) => (None, format!("{t}. Continue only if you know that your graphics card supports Vulkan.")) };
                check_line(ui, &pal, good, "Graphics card", &text);
                match &c.version { Some(v) => check_line(ui, &pal, Some(true), "Release", &format!("{} is made for {} on Minecraft {}", v.version_number, p.loader.kind.name(), p.game_version)), None => check_line(ui, &pal, Some(false), "Release", c.blockers.last().map(|s| s.as_str()).unwrap_or("None")) }
                if c.version.is_some() {
                    match c.conflicts.len() { 0 => check_line(ui, &pal, Some(true), "Known conflicts", "None of the installed mods is known to clash"), n => check_line(ui, &pal, None, "Known conflicts", &format!("{n} would be switched off: {}", c.conflicts.iter().map(|x| x.1.as_str()).collect::<Vec<_>>().join(", "))) }
                    if !c.unverified.is_empty() { check_line(ui, &pal, None, "Not verified", &format!("{}. Nobody has stated whether these work with VulkanMod.", c.unverified.join(", "))); }
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if primary_if(ui, &pal, c.possible() && idle, "Review change").clicked() { self.dialog = Some(Dialog::Vulkan { id: p.id, check: Box::new(c.clone()), copy: true }); }
                    if ui.button("Check again").clicked() { again = true; }
                });
            }
            Load::Failed(e) => { let t = format!("The check could not be completed. {e}"); notice(ui, &pal, Icon::Warning, pal.warn, &t); again = ui.button("Try again").clicked(); }
            _ => { ui.horizontal(|ui| { ui.spinner(); ui.label("Checking graphics card, release and installed mods"); }); }
        }
        if again { self.performance.checked = None; }
    }

    fn perf_graphics(&mut self, ui: &mut Ui, p: &Profile) {
        let pal = self.pal;
        self.options_state(ui, p);
        subheading(ui, "Presets");
        ui.label(muted(&pal, "You see every value before anything changes."));
        let free = !self.running.contains_key(&p.id);
        for (i, x) in PRESETS.iter().enumerate() { row(ui, &pal, x.name, x.about, |ui| if ui.add_enabled(free, egui::Button::new("Review")).accessible_name(format!("Review {}", x.name)).clicked() { self.dialog = Some(Dialog::Preset { id: p.id, index: i }); }); }
        row(ui, &pal, "Restore defaults", "Removes all video settings below, so Minecraft uses its own defaults again.", |ui| if ui.add_enabled(free, egui::Button::new("Restore")).clicked() {
            let e: Vec<_> = VIDEO.iter().map(|k| k.key).chain(["graphicsPreset"]).map(|k| (k.to_owned(), None)).collect();
            self.change_options(p.clone(), &e);
            self.toast(true, "Video settings are back to Minecraft's defaults");
        });
        subheading(ui, "Video settings");
        self.known_rows(ui, p, &VIDEO);
    }

    fn perf_memory(&mut self, ui: &mut Ui, p: &Profile) {
        let pal = self.pal;
        let mut mb = self.performance.memory.filter(|m| m.0 == p.id).map(|m| m.1).unwrap_or(p.memory_mb);
        let r = memory_slider(ui, &pal, &mut mb);
        if mb != p.memory_mb { self.performance.memory = Some((p.id, mb)); }
        // Written once, when the slider is released.
        let mut save = (mb != p.memory_mb && !r.dragged() && !r.has_focus() || r.drag_stopped() || r.lost_focus()).then_some(mb).filter(|m| *m != p.memory_mb);
        let usual = default_memory_mb(northstar_core::sys::total_memory_mb());
        if ui.add_enabled(mb != usual, egui::Button::new(format!("Reset to {:.2} GB", usual as f32 / 1024.0))).on_hover_text("NorthstarClient's default for a computer with this much memory").clicked() { save = Some(usual); }
        if let Some(m) = save { self.performance.memory = None; let mut q = p.clone(); q.memory_mb = m; self.store(q); }
        ui.add_space(8.0);
        subheading(ui, "Start");
        row(ui, &pal, "After launch", "Minimizing NorthstarClient leaves a little more graphics power to the game.", |ui| { let v = &mut self.settings.after_launch; let old = *v; ComboBox::from_id_salt("after-launch").selected_text(if *v == AfterLaunch::KeepOpen { "Stay open" } else { "Minimize" }).show_ui(ui, |ui| { ui.selectable_value(v, AfterLaunch::KeepOpen, "Stay open"); ui.selectable_value(v, AfterLaunch::Minimize, "Minimize"); }).response.accessible_name("After launch"); if old != *v { self.save_settings(); } });
        row(ui, &pal, "Java, JVM arguments and window", "NorthstarClient uses the Java version and arguments that Mojang recommends for each Minecraft version. Changing them rarely helps.", |ui| if ui.button("Open profile settings").clicked() { self.open_profile(p.id, Tab::Settings); });
    }

    fn perf_benchmark(&mut self, ui: &mut Ui, p: &Profile) {
        let pal = self.pal;
        if self.performance.asked != Some(p.id) { self.performance.asked = Some(p.id); self.performance.runs = None; self.be.load_benchmarks(p.clone()); }
        ui.add(egui::Label::new("Experimental. Plays a temporary copy of one of your worlds with fixed settings, and reads the frames per second that Minecraft reports. Run it once before a change and once after it, with the same settings.").wrap());
        ui.add(egui::Label::new(muted(&pal, "Results vary with hardware, drivers, game version, mods and whatever else your computer is doing. Creatures and weather differ between runs, so repeat a test before you trust a small difference. Your world and your options are not changed.")).wrap());
        let Some((_, runs, supported)) = self.performance.runs.clone().filter(|r| r.0 == p.id) else { ui.spinner(); return };
        subheading(ui, "New test");
        let worlds = bench::worlds(&self.be.paths, p);
        let s = &mut self.performance.setup;
        if !worlds.contains(&s.world) { s.world = worlds.first().cloned().unwrap_or_default(); }
        if !supported { notice(ui, &pal, Icon::Warning, pal.warn, &format!("Minecraft {} does not report its frame rate, so this test is not available for it. Use the F3 screen in the game instead.", p.game_version)); }
        else if worlds.is_empty() { notice(ui, &pal, Icon::Warning, pal.warn, "This profile has no world yet. Create one in the game, stand where you want to measure, then leave it."); }
        else {
            row(ui, &pal, "World", "The test starts where you last stood.", |ui| ComboBox::from_id_salt("world").selected_text(&s.world).width(220.0).show_ui(ui, |ui| for w in &worlds { ui.selectable_value(&mut s.world, w.clone(), w); }).response.accessible_name("World"));
            row(ui, &pal, "View distance", "", |ui| ui.add(egui::Slider::new(&mut s.render_distance, 2..=32).suffix(" chunks")).accessible_name("View distance"));
            row(ui, &pal, "Window size", "", |ui| ComboBox::from_id_salt("size").selected_text(format!("{} by {}", s.window.0, s.window.1)).show_ui(ui, |ui| for w in [(1280, 720), (1600, 900), (1920, 1080), (2560, 1440)] { ui.selectable_value(&mut s.window, w, format!("{} by {}", w.0, w.1)); }).response.accessible_name("Window size"));
            row(ui, &pal, "Duration", &format!("After {} seconds of warm-up.", bench::WARMUP), |ui| ComboBox::from_id_salt("duration").selected_text(format!("{} seconds", s.seconds)).show_ui(ui, |ui| for n in [30, 60, 120, 300] { ui.selectable_value(&mut s.seconds, n, format!("{n} seconds")); }).response.accessible_name("Duration"));
            let (setup, ready) = (s.clone(), self.accounts.current().is_some());
            let idle = !self.running.contains_key(&p.id) && self.job_for(p.id).is_none();
            if !ready { ui.label(muted(&pal, "Sign in first: the test starts Minecraft with your account.")); }
            if primary_if(ui, &pal, ready && idle, "Start test").clicked() { self.be.benchmark(p.clone(), setup, self.accounts.selected.clone(), self.settings.client_id(), self.play_with(false, false)); }
            if let Some(j) = self.job_for(p.id).cloned() { ui.horizontal(|ui| { ui.label(&j.stage); crate::downloads::progress(ui, &pal, &j, 200.0); if ui.button("Cancel").clicked() { self.be.jobs.cancel(j.id); } }); }
        }
        subheading(ui, "Results");
        if runs.is_empty() { ui.label(muted(&pal, "No tests yet.")); return; }
        ui.add(egui::Label::new(muted(&pal, "Minecraft reports one value for each second, which hides single slow frames. For frame times, record the test with Intel's free PresentMon tool and add its CSV file to the result.")).wrap());
        let base = self.performance.baseline.and_then(|b| runs.iter().find(|r| r.id == b)).unwrap_or(&runs[0]).clone();
        for r in runs.iter().rev() {
            card(&pal).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let is_base = r.id == base.id;
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{:.0} FPS on average", r.average())).font(theme::strong(16.0)));
                    if is_base { badge(ui, "Baseline", pal.star); } else {
                        let diff = r.differences(&base);
                        if diff.is_empty() { let d = (r.average() / base.average().max(0.1) - 1.0) * 100.0; badge(ui, &if d.abs() < 3.0 { "About the same as the baseline".to_owned() } else { format!("{:.0}% {} than the baseline", d.abs(), if d > 0.0 { "faster" } else { "slower" }) }, if d.abs() < 3.0 { pal.muted } else if d > 0.0 { pal.good } else { pal.warn }); } else { badge(ui, "Not comparable", pal.warn).on_hover_text(format!("Different {}", diff.join(", "))); }
                    }
                });
                sparkline(ui, &pal, &r.fps);
                ui.add(egui::Label::new(format!("95% of all seconds reached {} FPS or more. Slowest second: {} FPS.", r.slow_seconds(), r.lowest())).wrap());
                if let Some(f) = &r.frames { ui.add(egui::Label::new(format!("PresentMon, {} frames: average {:.0} FPS, half of all frames within {:.1} ms, 95% within {:.1} ms, 99% within {:.1} ms.", f.count, f.average_fps, f.median_ms, f.p95_ms, f.p99_ms)).wrap()); }
                ui.add(egui::Label::new(muted(&pal, format!("{} · {} · Minecraft {} · {} · {} mods · {:.1} GB · “{}”, {} chunks, {} by {}, {} s", ago(r.at), r.renderer, r.game_version, r.loader, r.mods, r.memory_mb as f32 / 1024.0, r.setup.world, r.setup.render_distance, r.setup.window.0, r.setup.window.1, r.setup.seconds))).wrap());
                ui.horizontal_wrapped(|ui| {
                    if !is_base && ui.button("Use as baseline").clicked() { self.performance.baseline = Some(r.id); }
                    if ui.button("Add PresentMon file").clicked() { self.be.pick(Pick::PresentMon(p.id, r.id), String::new()); }
                    if ui.button("Remove").accessible_name("Remove result").clicked() { let x = bench::remove(&self.be.paths, p, r.id); self.report(x); self.be.load_benchmarks(p.clone()); }
                });
            });
        }
    }
}

fn check_line(ui: &mut Ui, p: &theme::Palette, good: Option<bool>, what: &str, text: &str) {
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
        let (i, c) = match good { Some(true) => (Icon::Check, p.good), Some(false) => (Icon::Close, p.bad), None => (Icon::Warning, p.warn) };
        icon(ui.painter(), r, i, c);
        ui.add(egui::Label::new(RichText::new(format!("{what}: {text}"))).wrap());
    });
}
fn sparkline(ui: &mut Ui, p: &theme::Palette, v: &[u32]) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
    let top = v.iter().copied().max().unwrap_or(1).max(1) as f32 * 1.1;
    let n = v.len().max(2) as f32 - 1.0;
    ui.painter().hline(r.x_range(), r.bottom(), egui::Stroke::new(1.0, p.line));
    ui.painter().line(v.iter().enumerate().map(|(i, f)| egui::pos2(r.left() + i as f32 / n * r.width(), r.bottom() - *f as f32 / top * r.height())).collect(), egui::Stroke::new(2.0, p.ice));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Image, true, format!("Frames per second over {} seconds", v.len())));
    if let Some(q) = resp.hover_pos() { let i = (((q.x - r.left()) / r.width() * n).round() as usize).min(v.len().saturating_sub(1)); if let Some(f) = v.get(i) { resp.on_hover_text(format!("Second {}: {f} FPS", i + 1)); } }
}
/// Profiles without Fabric can't use VulkanMod at all; the creation dialog uses this to hide the offer.
pub fn offers_vulkan(k: LoaderKind) -> bool { k == LoaderKind::Fabric }
