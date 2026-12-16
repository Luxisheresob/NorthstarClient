//! Settings › Accounts › Launcher access: confirm an email address and see what the project decided.
use crate::backend::Msg;
use crate::widgets::*;
use crate::{App, theme};
use egui::{RichText, TextEdit, Ui};
use northstar_core::access::{Confirmed, Status, Ticket};
use northstar_core::{Error, access};
use std::time::{Duration, Instant};

/// The service sends at most one code a minute to an address.
const AGAIN: Duration = Duration::from_secs(60);

pub enum Step { Sent(Ticket), Is(Confirmed), Gone }

#[derive(Default)]
pub struct View {
    email: String, code: String,
    ticket: Option<(Ticket, Instant)>,
    /// The person wants to correct the address.
    editing: bool,
    /// Read from the credential store once.
    known: Option<Option<Confirmed>>,
    busy: bool,
    error: Option<Error>,
}
impl View {
    pub(crate) fn receive(&mut self, r: northstar_core::Result<Step>, saved: Option<Confirmed>) {
        self.busy = false;
        self.error = None;
        match r {
            Ok(Step::Sent(t)) => { self.ticket = Some((t, Instant::now())); self.editing = false; self.code.clear(); }
            Ok(Step::Is(c)) => { self.known = Some(Some(c)); self.ticket = None; self.code.clear(); self.email.clear(); }
            Ok(Step::Gone) => *self = View { known: Some(None), ..Default::default() },
            Err(e) => { self.error = Some(e); self.known = Some(saved); }
        }
    }
}

impl App {
    pub(crate) fn access_section(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        subheading(ui, "Launcher access (optional)");
        let Some(host) = self.be.http.access().and_then(|u| u.host_str().map(str::to_owned)) else {
            ui.add(egui::Label::new(muted(&pal, "Not available in this build, because it has no access service. Nothing in NorthstarClient needs it.")).wrap());
            return;
        };
        ui.add(egui::Label::new(muted(&pal, format!("Ask the NorthstarClient project for access with your email address. This is not a Minecraft sign-in: you still need your own Microsoft account that owns the game. Contacts {host} only when you press a button here."))).wrap());
        if !self.settings.privacy.access {
            notice(ui, &pal, Icon::Warning, pal.muted, "Access requests are switched off in Settings › Privacy.");
            return;
        }
        ui.add_space(4.0);
        let be = self.be.clone();
        let v = &mut self.access;
        let known = v.known.get_or_insert_with(|| access::load(&*be.secrets)).clone();
        let mut go: Option<Box<dyn FnOnce() -> northstar_core::Result<Step> + Send>> = None;
        ui.add_enabled_ui(!v.busy, |ui| {
            if let Some(c) = known {
                card(&pal).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&c.email).font(theme::strong(16.0)));
                        let (t, col) = match c.status { Status::Pending => ("Pending", pal.warn), Status::Approved => ("Approved", pal.good), Status::Rejected => ("Not approved", pal.bad) };
                        badge(ui, t, col);
                    });
                    let about = match c.status { Status::Pending => "Your address is confirmed. An administrator still has to decide. You get an email with the outcome.", Status::Approved => "The project approved your request.", Status::Rejected => "The project did not approve your request." };
                    ui.label(about);
                    ui.label(muted(&pal, format!("Checked {}", ago(c.checked))));
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Check status").clicked() { let (b, c) = (be.clone(), c.clone()); go = Some(Box::new(move || access::refresh(&b.http, &*b.secrets, &c).map(Step::Is))); }
                        if ui.button("Delete my address").on_hover_text("Removes it from the access service and from this computer").clicked() { let b = be.clone(); go = Some(Box::new(move || access::forget(&b.http, &*b.secrets, &c).map(|_| Step::Gone))); }
                    });
                });
                return;
            }
            let sent = v.ticket.clone().filter(|_| !v.editing);
            if let Some((t, at)) = sent {
                if t.preview { notice(ui, &pal, Icon::Warning, pal.warn, "The access service runs in development mode. No email was sent; the message is in the outbox folder of the service."); } else { ui.add(egui::Label::new(format!("If {} can receive mail, a code arrives within a few minutes. Look in the spam folder too. It is valid for 15 minutes.", t.email)).wrap()); }
                ui.horizontal_wrapped(|ui| {
                    let l = ui.label("Code");
                    let r = ui.add(TextEdit::singleline(&mut v.code).desired_width(120.0).char_limit(9).hint_text("6 digits")).labelled_by(l.id);
                    let ready = v.code.chars().filter(|c| c.is_ascii_digit()).count() == 6;
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if primary_if(ui, &pal, ready, "Confirm address").clicked() || enter && ready { let (b, t, c) = (be.clone(), t.clone(), v.code.clone()); go = Some(Box::new(move || access::verify(&b.http, &*b.secrets, &t, &c).map(Step::Is))); }
                });
                ui.horizontal_wrapped(|ui| {
                    let left = AGAIN.saturating_sub(at.elapsed()).as_secs();
                    if ui.add_enabled(left == 0, egui::Button::new("Send another code")).clicked() { let (b, t) = (be.clone(), t.clone()); go = Some(Box::new(move || access::request(&b.http, &t.email, Some(&t)).map(Step::Sent))); }
                    if left > 0 { ui.label(muted(&pal, format!("possible in {left} s"))); ui.ctx().request_repaint_after(Duration::from_millis(500)); }
                    if ui.button("Correct the address").clicked() { v.email = t.email.clone(); v.editing = true; v.error = None; }
                });
            } else {
                ui.horizontal_wrapped(|ui| {
                    let l = ui.label("Email address");
                    ui.add(TextEdit::singleline(&mut v.email).desired_width(260.0).char_limit(254)).labelled_by(l.id);
                    if primary_if(ui, &pal, v.email.trim().contains('@'), "Send code").clicked() { let (b, e, old) = (be.clone(), v.email.clone(), v.ticket.as_ref().map(|t| t.0.clone())); go = Some(Box::new(move || access::request(&b.http, &e, old.as_ref()).map(Step::Sent))); }
                    if v.ticket.is_some() && ui.button("Back").clicked() { v.editing = false; }
                });
            }
        });
        if v.busy { ui.horizontal(|ui| { ui.spinner(); ui.label("Contacting the access service"); }); }
        if let Some(e) = &v.error { let t = e.to_string(); ui.add_space(4.0); notice(ui, &pal, Icon::Warning, pal.bad, &t); }
        if let Some(f) = go {
            (v.busy, v.error) = (true, None);
            std::thread::spawn(move || { let r = f(); let saved = access::load(&*be.secrets); be.send(Msg::Access(r, saved)); });
        }
    }
}
