use crate::theme::Palette;
use crate::widgets::*;
use crate::{App, page, theme};
use egui::accesskit::Role;
use egui::{Align, Layout, RichText, Sense, Ui, WidgetInfo, vec2};
use northstar_core::jobs::{JobStatus, JobView, Part};

/// Real progress only: a bar appears when the amount of work is known, otherwise just the stage text.
pub fn progress(ui: &mut Ui, p: &Palette, j: &JobView, width: f32) {
    let Some(f) = j.fraction() else { return };
    let (r, resp) = ui.allocate_exact_size(vec2(width, 18.0), Sense::hover());
    let bar = egui::Rect::from_center_size(r.center(), vec2(width, 8.0));
    ui.painter().rect_filled(bar, 4, p.raised);
    ui.painter().rect_stroke(bar, 4, egui::Stroke::new(1.0, p.line), egui::StrokeKind::Inside);
    ui.painter().rect_filled(egui::Rect::from_min_size(bar.min, vec2((width * f).max(8.0).min(width), 8.0)), 4, p.ice);
    resp.widget_info(|| WidgetInfo::labeled(Role::ProgressIndicator, true, format!("{}: {:.0} percent", j.title, f * 100.0)));
}

pub fn numbers(j: &JobView) -> String {
    let mut v = vec![];
    if j.bytes.1 > 0 { v.push(format!("{} of {}", size(j.bytes.0.min(j.bytes.1)), size(j.bytes.1))); }
    if j.items.1 > 1 { v.push(format!("{} of {} files", j.items.0, j.items.1)); }
    if let Some(s) = j.speed { v.push(format!("{}/s", size(s))); if j.bytes.1 > j.bytes.0 { let left = (j.bytes.1 - j.bytes.0) / s.max(1); if left > 3 { v.push(format!("about {} left", span(left))); } } }
    v.join(" · ")
}

impl App {
    pub(crate) fn downloads_view(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        page(ui, "downloads", |ui| {
            ui.horizontal(|ui| {
                heading(ui, "Downloads");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| if self.jobs.iter().any(|j| !j.running()) && ui.button("Clear finished").clicked() { self.be.jobs.clear_finished(); });
            });
            if self.jobs.is_empty() { empty(ui, &pal, "Nothing is downloading", "Game files, Java, mods and imports appear here while they are in progress.", None); return; }
            for (title, running) in [("In progress", true), ("Earlier", false)] {
                let list: Vec<_> = self.jobs.iter().filter(|j| j.running() == running).cloned().collect();
                if list.is_empty() { continue; }
                subheading(ui, title);
                for j in list {
                    card(&pal).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.add(egui::Label::new(RichText::new(&j.title).font(theme::strong(15.0))).truncate());
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| match &j.status {
                                JobStatus::Running => if ui.add_enabled(!j.cancelling, egui::Button::new(if j.cancelling { "Cancelling" } else { "Cancel" })).clicked() { self.be.jobs.cancel(j.id); },
                                s => {
                                    if j.can_retry && ui.button("Retry").clicked() { self.be.jobs.retry(j.id); }
                                    match s { JobStatus::Done => badge(ui, "Finished", pal.good), JobStatus::Cancelled => badge(ui, "Cancelled", pal.muted), _ => badge(ui, "Failed", pal.bad) };
                                }
                            });
                        });
                        match &j.status {
                            JobStatus::Running => {
                                ui.label(muted(&pal, &j.stage));
                                progress(ui, &pal, &j, ui.available_width());
                                let n = numbers(&j);
                                if !n.is_empty() { ui.label(muted(&pal, n)); }
                            }
                            JobStatus::Failed(e) => { ui.add(egui::Label::new(e.to_string()).wrap()); ui.label(muted(&pal, e.hint())); }
                            JobStatus::Cancelled => { ui.label(muted(&pal, if j.stage == "Moving to the recycle bin" { "Stopped. What was already moved is in the recycle bin." } else { "Stopped before anything was changed." })); }
                            JobStatus::Done => {}
                        }
                        if j.parts.len() > 1 {
                            let (over, n) = (!j.running(), j.parts.len());
                            egui::CollapsingHeader::new(format!("{n} items")).id_salt(("parts", j.id)).default_open(true).show(ui, |ui| for (name, p) in &j.parts {
                                let (t, c) = match p { Part::Failed(e) => (format!("Failed: {e}"), pal.bad), Part::Installed => ("Installed".into(), pal.good), _ if over => ("Not installed".into(), pal.muted), Part::Waiting => ("Waiting".into(), pal.muted), Part::Busy => ("Downloading".into(), pal.ice), Part::Ready => ("Downloaded and verified".into(), pal.ice) };
                                ui.add(egui::Label::new(RichText::new(format!("{name}: {t}")).color(c)).wrap());
                            });
                            if matches!(j.status, JobStatus::Failed(_)) { ui.label(muted(&pal, "Nothing from this batch was installed. Your profile is as it was before.")); }
                        }
                    });
                }
            }
        });
    }
}
