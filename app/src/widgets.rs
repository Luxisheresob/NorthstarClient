//! Shared building blocks: icons drawn as vectors, buttons, badges, rows and the profile emblem.
use crate::scene::{self, Kind};
use crate::theme::{self, Palette};
use egui::accesskit::Role;
use egui::{Align, Align2, Button, Color32, CornerRadius, FontId, Frame, Layout, Margin, Painter, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2};
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Icon { Library, Compass, Download, Gear, Play, Stop, More, Plus, Folder, Close, Up, Down, Refresh, Warning, Check, Person, Back, Gauge, World, Server }

pub fn icon(p: &Painter, r: Rect, i: Icon, color: Color32) {
    let s = r.width().min(r.height());
    let c = r.center();
    let at = |x: f32, y: f32| pos2(c.x + x * s, c.y + y * s);
    let st = Stroke::new((s / 11.0).max(1.4), color);
    let line = |pts: &[(f32, f32)]| { p.line(pts.iter().map(|(x, y)| at(*x, *y)).collect(), st); };
    let fill = |pts: &[(f32, f32)]| { p.add(egui::Shape::convex_polygon(pts.iter().map(|(x, y)| at(*x, *y)).collect(), color, Stroke::NONE)); };
    match i {
        Icon::Library => for (x, h) in [(-0.3, 0.36), (-0.02, 0.26), (0.26, 0.36)] { p.rect_stroke(Rect::from_min_max(at(x - 0.1, 0.36 - 2.0 * h), at(x + 0.1, 0.36)), CornerRadius::same(2), st, StrokeKind::Middle); },
        Icon::Compass => { p.circle_stroke(c, 0.4 * s, st); fill(&[(0.2, -0.2), (0.07, 0.07), (-0.2, 0.2), (-0.07, -0.07)]); }
        Icon::Download => { line(&[(0.0, -0.36), (0.0, 0.14)]); line(&[(-0.2, -0.06), (0.0, 0.14), (0.2, -0.06)]); line(&[(-0.34, 0.2), (-0.34, 0.36), (0.34, 0.36), (0.34, 0.2)]); }
        Icon::Gear => { for (y, x) in [(-0.24, 0.12), (0.0, -0.14), (0.24, 0.06)] { line(&[(-0.38, y), (0.38, y)]); p.circle_filled(at(x, y), 0.1 * s, color); } }
        Icon::Play => fill(&[(-0.2, -0.3), (0.34, 0.0), (-0.2, 0.3)]),
        Icon::Stop => { p.rect_filled(Rect::from_center_size(c, Vec2::splat(0.5 * s)), CornerRadius::same(2), color); }
        Icon::More => for x in [-0.28, 0.0, 0.28] { p.circle_filled(at(x, 0.0), 0.075 * s, color); },
        Icon::Plus => { line(&[(-0.3, 0.0), (0.3, 0.0)]); line(&[(0.0, -0.3), (0.0, 0.3)]); }
        Icon::Folder => line(&[(-0.38, 0.3), (-0.38, -0.28), (-0.1, -0.28), (0.0, -0.16), (0.38, -0.16), (0.38, 0.3), (-0.38, 0.3)]),
        Icon::Close => { line(&[(-0.24, -0.24), (0.24, 0.24)]); line(&[(-0.24, 0.24), (0.24, -0.24)]); }
        Icon::Up => line(&[(-0.24, 0.12), (0.0, -0.12), (0.24, 0.12)]),
        Icon::Down => line(&[(-0.24, -0.12), (0.0, 0.12), (0.24, -0.12)]),
        Icon::Gauge => { let pts = (0..=16).map(|k| { let a = (160.0 + k as f32 * 13.75f32).to_radians(); at(0.38 * a.cos(), 0.1 + 0.38 * a.sin()) }).collect(); p.line(pts, st); line(&[(0.0, 0.1), (0.18, -0.12)]); p.circle_filled(at(0.0, 0.1), 0.07 * s, color); }
        // A block of land, seen from one corner.
        Icon::World => { line(&[(0.0, -0.42), (0.38, -0.2), (0.38, 0.2), (0.0, 0.42), (-0.38, 0.2), (-0.38, -0.2), (0.0, -0.42)]); line(&[(-0.38, -0.2), (0.0, 0.02), (0.38, -0.2)]); line(&[(0.0, 0.02), (0.0, 0.42)]); }
        Icon::Server => for y in [-0.2, 0.2] { p.rect_stroke(Rect::from_min_max(at(-0.4, y - 0.15), at(0.4, y + 0.15)), CornerRadius::same(2), st, StrokeKind::Middle); p.circle_filled(at(-0.24, y), 0.05 * s, color); line(&[(0.02, y), (0.26, y)]); },
        Icon::Back => line(&[(0.12, -0.26), (-0.14, 0.0), (0.12, 0.26)]),
        Icon::Refresh => { let pts = (0..=20).map(|k| { let a = (k as f32 / 20.0 * 290.0 - 60.0).to_radians(); at(0.32 * a.cos(), 0.32 * a.sin()) }).collect(); p.line(pts, st); line(&[(-0.02, -0.42), (0.18, -0.28), (0.02, -0.1)]); }
        Icon::Warning => { line(&[(0.0, -0.36), (0.4, 0.32), (-0.4, 0.32), (0.0, -0.36)]); line(&[(0.0, -0.1), (0.0, 0.1)]); p.circle_filled(at(0.0, 0.21), 0.045 * s, color); }
        Icon::Check => line(&[(-0.28, 0.02), (-0.08, 0.22), (0.3, -0.2)]),
        Icon::Person => { p.circle_stroke(at(0.0, -0.16), 0.17 * s, st); let pts = (0..=12).map(|k| { let a = (180.0 + k as f32 * 15.0f32).to_radians(); at(0.32 * a.cos(), 0.36 + 0.3 * a.sin()) }).collect(); p.line(pts, st); }
    }
}

pub fn primary(ui: &mut Ui, p: &Palette, text: &str) -> Response { primary_if(ui, p, true, text) }
pub fn primary_if(ui: &mut Ui, p: &Palette, on: bool, text: &str) -> Response {
    // The focus ring has to stand out on the amber fill, so the outline switches to white.
    // Added directly instead of in a scope, so it moves to the next line as a whole where space is tight.
    let before = ui.visuals().widgets.clone();
    ui.visuals_mut().widgets.active.bg_stroke = Stroke::new(2.0, p.text);
    ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
    let light = ui.painter().add(egui::Shape::Noop);
    let r = ui.add_enabled(on, Button::new(RichText::new(text).font(theme::strong(15.0)).color(p.on_star)).fill(p.star).wrap_mode(egui::TextWrapMode::Extend));
    ui.visuals_mut().widgets = before;
    // The one warm light on the page. It grows a little under the pointer.
    if on && !p.high_contrast { ui.painter().set(light, egui::Shadow { offset: [0, 2], blur: if r.hovered() { 24 } else { 16 }, spread: 0, color: p.star.gamma_multiply(if r.hovered() { 0.42 } else { 0.24 }) }.as_shape(r.rect, CornerRadius::same(theme::RADIUS))); }
    r
}
/// The large Play button, with its sign.
pub fn play(ui: &mut Ui, p: &Palette) -> Response {
    let r = primary(ui, p, "          Play      ").accessible_name("Play");
    icon(ui.painter(), Rect::from_center_size(pos2(r.rect.left() + 32.0, r.rect.center().y), Vec2::splat(16.0)), Icon::Play, p.on_star);
    r
}
pub fn danger(ui: &mut Ui, p: &Palette, text: &str) -> Response { ui.add(Button::new(RichText::new(text).color(p.bad)).stroke(Stroke::new(1.0, p.bad))) }

pub fn icon_button(ui: &mut Ui, p: &Palette, i: Icon, label: &str) -> Response { icon_button_if(ui, p, true, i, label) }
pub fn icon_button_if(ui: &mut Ui, p: &Palette, on: bool, i: Icon, label: &str) -> Response {
    ui.add_enabled_ui(on, |ui| {
        let (r, resp) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
        resp.widget_info(|| WidgetInfo::labeled(Role::Button, on, label));
        let v = ui.style().interact(&resp);
        if resp.hovered() || resp.has_focus() { ui.painter().rect(r, v.corner_radius, p.raised, v.bg_stroke, StrokeKind::Inside); }
        icon(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(18.0)), i, if on { p.text } else { p.muted });
        resp.on_hover_text(label)
    }).inner
}

/// An on/off switch that announces itself as a checkbox.
pub fn switch(ui: &mut Ui, p: &Palette, on: &mut bool, label: &str) -> Response {
    let (r, mut resp) = ui.allocate_exact_size(vec2(44.0, 26.0), Sense::click());
    if resp.clicked() { *on = !*on; resp.mark_changed(); }
    resp.widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), *on, label));
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, ui.style().animation_time);
    let track = Rect::from_center_size(r.center(), vec2(42.0, 22.0));
    let ring = if resp.has_focus() { Stroke::new(2.0, p.text) } else { Stroke::new(1.0, if *on { p.ice } else { p.muted }) };
    let fill = if *on { if p.high_contrast { p.ice } else { Color32::from_rgb(0x3C, 0x7D, 0x8C) } } else { p.rail };
    ui.painter().rect(track, CornerRadius::same(11), fill, ring, StrokeKind::Inside);
    let knob = if *on && p.high_contrast { p.rail } else { p.text };
    ui.painter().circle_filled(pos2(egui::lerp(track.left() + 11.0..=track.right() - 11.0, t), track.center().y), 7.0, knob);
    resp
}

pub fn badge(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let g = ui.painter().layout_no_wrap(text.into(), FontId::proportional(13.0), color);
    let (r, resp) = ui.allocate_exact_size(g.size() + vec2(16.0, 6.0), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(7), ui.visuals().extreme_bg_color.gamma_multiply(0.55));
    ui.painter().rect(r, CornerRadius::same(7), color.gamma_multiply(if ui.visuals().panel_fill == Color32::BLACK { 0.0 } else { 0.10 }), Stroke::new(1.0, color.gamma_multiply(0.38)), StrokeKind::Inside);
    ui.painter().galley(r.min + vec2(8.0, 3.0), g, color);
    resp.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    resp
}
pub fn muted(p: &Palette, t: impl Into<String>) -> RichText { RichText::new(t).color(p.muted) }
pub fn card(p: &Palette) -> Frame { Frame::new().fill(p.panel).stroke(Stroke::new(1.0, if p.high_contrast { p.line } else { p.line.gamma_multiply(0.55) })).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(16)) }

/// A coloured notice with an icon, so meaning never depends on colour alone.
pub fn notice(ui: &mut Ui, p: &Palette, i: Icon, color: Color32, text: &str) {
    Frame::new().stroke(Stroke::new(1.0, color.gamma_multiply(0.6))).corner_radius(CornerRadius::same(8)).inner_margin(Margin::symmetric(12, 10)).show(ui, |ui| {
        ui.horizontal_top(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
            icon(ui.painter(), r, i, color);
            ui.add(egui::Label::new(RichText::new(text).color(p.text)).wrap());
        });
    });
}

/// Centred explanation with an optional action. Returns true when the action was chosen.
pub fn empty(ui: &mut Ui, p: &Palette, title: &str, body: &str, action: Option<&str>) -> bool {
    let mut hit = false;
    ui.add_space(36.0);
    ui.vertical_centered(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(300.0, 132.0), Sense::hover());
        if !p.high_contrast { scene::show(ui, r, 12, 11, Kind::Wide); }
        let r = Rect::from_min_max(r.min + vec2(50.0, 8.0), r.max - vec2(100.0, 60.0));
        emblem(ui.painter(), r, Uuid::from_u128(0x5f3a_91c2_77de_4b01_a35c_9d10_44e2_8b67), p, 0.75);
        ui.add_space(8.0);
        ui.label(RichText::new(title).text_style(theme::title()));
        ui.set_max_width(460.0);
        ui.label(muted(p, body));
        if let Some(a) = action { ui.add_space(6.0); hit = primary(ui, p, a).clicked(); }
    });
    ui.add_space(24.0);
    hit
}

/// Right-aligned buttons that take only the height they need.
pub fn right<R>(ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R {
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 36.0), Layout::right_to_left(Align::Center), f).inner
}

/// Label and explanation on the left, control on the right. Stacks when space is tight.
pub fn row<R>(ui: &mut Ui, p: &Palette, label: &str, about: &str, control: impl FnOnce(&mut Ui) -> R) -> R {
    let texts = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.add(egui::Label::new(RichText::new(label)).wrap());
        if !about.is_empty() { ui.add(egui::Label::new(muted(p, about).text_style(egui::TextStyle::Small)).wrap()); }
    };
    let w = ui.available_width();
    
    if w > 620.0 {
        let tw = (w * 0.52).min(560.0);
        let tall = |s: &str, f: egui::TextStyle| ui.painter().layout(s.into(), f.resolve(ui.style()), p.text, tw).size().y;
        let text_h = tall(label, egui::TextStyle::Body) + if about.is_empty() { 0.0 } else { 2.0 + tall(about, egui::TextStyle::Small) };
        let (r, _) = ui.allocate_exact_size(vec2(w, (text_h + 14.0).max(48.0)), Sense::hover());
        let left = egui::Rect::from_min_size(egui::pos2(r.left(), r.center().y - text_h / 2.0), vec2(tw, text_h));
        ui.scope_builder(egui::UiBuilder::new().max_rect(left).layout(Layout::top_down(Align::Min)), texts);
        let right = egui::Rect::from_min_max(egui::pos2(left.right() + 12.0, r.top()), r.max);
        let out = ui.scope_builder(egui::UiBuilder::new().max_rect(right).layout(Layout::right_to_left(Align::Center)), control).inner;
        ui.advance_cursor_after_rect(r);
        ui.painter().hline(r.x_range(), r.bottom() + 1.0, Stroke::new(1.0, p.line.gamma_multiply(0.4)));
        out
    } else {
        let out = ui.vertical(|ui| { texts(ui); ui.horizontal_wrapped(control).inner }).inner;
        ui.painter().hline(ui.min_rect().x_range(), ui.cursor().top(), Stroke::new(1.0, p.line.gamma_multiply(0.4)));
        ui.add_space(8.0);
        out
    }
}
pub fn heading(ui: &mut Ui, t: &str) { let r = ui.heading(t); r.widget_info(|| WidgetInfo::labeled(Role::Heading, true, t)); }
pub fn subheading(ui: &mut Ui, t: &str) { if ui.layout().is_vertical() { ui.add_space(8.0); } let r = ui.label(RichText::new(t).text_style(theme::title())); r.widget_info(|| WidgetInfo::labeled(Role::Heading, true, t)); }

pub fn tab(ui: &mut Ui, p: &Palette, on: bool, text: &str) -> Response {
    let f = if on { theme::strong(15.0) } else { FontId::proportional(15.0) };
    let g = ui.painter().layout_no_wrap(text.into(), f, if on { p.text } else { p.muted });
    let (r, resp) = ui.allocate_exact_size(g.size() + vec2(16.0, 16.0), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(Role::Tab, true, on, text));
    if resp.has_focus() { ui.painter().rect_stroke(r, CornerRadius::same(6), Stroke::new(2.0, p.star), StrokeKind::Inside); } else if resp.hovered() { ui.painter().rect_filled(r, CornerRadius::same(6), p.raised.gamma_multiply(0.6)); }
    ui.painter().galley(r.min + vec2(8.0, 8.0), g, p.text);
    if on { ui.painter().hline(r.left() + 8.0..=r.right() - 8.0, r.bottom() - 1.0, Stroke::new(2.0, p.star)); }
    resp
}

/// Small deterministic generator so an emblem never changes.
struct Rng(u64);
impl Rng { fn next(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 40) as f32 / (1u64 << 24) as f32 } }

/// A profile's picture: its own landscape with its constellation in the sky.
pub fn portrait(ui: &Ui, r: Rect, id: Uuid, pal: &Palette) {
    if pal.high_contrast { emblem(ui.painter(), r, id, pal, 1.0); return; }
    scene::show(ui, r, 8, scene_of(id), Kind::Tile);
    ui.painter().rect_stroke(r, CornerRadius::same(8), Stroke::new(1.0, Color32::from_white_alpha(26)), StrokeKind::Inside);
}
pub fn scene_of(id: Uuid) -> u64 { let b = id.as_u128(); b as u64 ^ (b >> 64) as u64 }
/// The side bar's night: darker below, with the zigzag of the mark far down.
pub fn rail_sky(p: &Painter, r: Rect, pal: &Palette) {
    if pal.high_contrast { return; }
    let (a, b) = (pal.rail.lerp_to_gamma(Color32::from_rgb(0x1A, 0x24, 0x55), 0.55), pal.rail);
    p.add(shade_shape(r, 0, [a, pal.rail.lerp_to_gamma(a, 0.7), b, b]));
    if r.width() < 120.0 || r.height() < 620.0 { return; }
    let at = |x: f32, y: f32| pos2(r.left() + r.width() * x, r.bottom() - 250.0 + 160.0 * y);
    let way = [at(0.18, 0.98), at(0.52, 0.86), at(0.30, 0.62), at(0.68, 0.52), at(0.44, 0.28), at(0.80, 0.06)];
    for w in way.windows(2) { p.line_segment([w[0], w[1]], Stroke::new(1.0, pal.ice.gamma_multiply(0.16))); }
    for (i, q) in way[..5].iter().enumerate() { p.circle_filled(*q, 1.4 + i as f32 * 0.2, pal.text.gamma_multiply(0.45)); }
    star(p, way[5], 9.0, pal.star.gamma_multiply(0.75));
    p.vline(r.right() - 0.5, r.y_range(), Stroke::new(1.0, pal.line.gamma_multiply(0.35)));
}

/// Every profile gets its own constellation, derived from its ID. The brightest star is amber.
pub fn emblem(p: &Painter, r: Rect, id: Uuid, pal: &Palette, strength: f32) {
    let b = id.as_bytes();
    let mut g = Rng(u64::from_le_bytes(b[..8].try_into().unwrap()) ^ u64::from_le_bytes(b[8..].try_into().unwrap()).rotate_left(21) | 1);
    for _ in 0..8 { g.next(); }
    let small = r.height() < 60.0;
    let n = if small { 5 } else { 6 + (b[3] % 3) as usize };
    let (w, h) = (r.width(), r.height());
    let unit = h.min(w);
    if !small { for _ in 0..(w * h / 1100.0).min(60.0) as usize { let q = pos2(r.left() + g.next() * w, r.top() + g.next() * h); p.circle_filled(q, 0.6 + g.next() * 0.6, pal.muted.gamma_multiply(0.28 * strength)); } }
    let mut stars: Vec<Pos2> = vec![];
    let mut tries = 0;
    while stars.len() < n && tries < 400 {
        tries += 1;
        let q = pos2(r.left() + w * (0.1 + 0.8 * g.next()), r.top() + h * (0.12 + 0.76 * g.next()));
        if stars.iter().all(|s| s.distance(q) > unit * 0.26) { stars.push(q); }
    }
    // Minimum spanning tree: joins all stars without crossing lines.
    let (mut joined, mut rest) = (vec![0usize], (1..stars.len()).collect::<Vec<_>>());
    while !rest.is_empty() {
        let (a, k) = joined.iter().flat_map(|a| (0..rest.len()).map(move |k| (*a, k))).min_by(|x, y| stars[x.0].distance(stars[rest[x.1]]).total_cmp(&stars[y.0].distance(stars[rest[y.1]]))).unwrap();
        let v = rest.remove(k);
        p.line_segment([stars[a], stars[v]], Stroke::new(if small { 1.0 } else { 1.4 }, pal.ice.gamma_multiply(0.5 * strength)));
        joined.push(v);
    }
    let main = (b[5] as usize) % stars.len().max(1);
    for (i, s) in stars.iter().enumerate() {
        if i == main { star(p, *s, unit * if small { 0.2 } else { 0.12 }, pal.star.gamma_multiply(strength.max(0.8))); } else { p.circle_filled(*s, (unit * (0.018 + 0.016 * g.next())).clamp(1.6, 4.5), pal.text.gamma_multiply(strength)); }
    }
}
/// Night behind the pages: a little lighter towards the top, with faint stars where nothing has to be read. Stands still.
pub fn night_sky(p: &Painter, r: Rect, pal: &Palette, stars: bool) {
    if pal.high_contrast { return; }
    let glow = Color32::from_rgb(0x16, 0x20, 0x4A);
    p.add(shade_shape(Rect::from_min_size(r.min, vec2(r.width(), r.height() * 0.55)), 0, [pal.sky.lerp_to_gamma(glow, 0.55), pal.sky.lerp_to_gamma(glow, 0.9), pal.sky, pal.sky]));
    if !stars { return; }
    let mut g = Rng(0x9E37_79B9_7F4A_7C15);
    for _ in 0..8 { g.next(); }
    for i in 0..(r.area() / 9000.0).min(260.0) as usize {
        let q = pos2(r.left() + g.next() * r.width(), r.top() + g.next() * r.height());
        let (s, a) = (0.5 + g.next() * 0.8, 0.12 + g.next() * 0.3);
        p.circle_filled(q, s, if i % 9 == 0 { pal.star } else { pal.muted }.gamma_multiply(a));
    }
}
/// A rectangle whose colour flows between its corners: top left, top right, bottom right, bottom left.
pub fn shade_shape(r: Rect, radius: u8, c: [Color32; 4]) -> egui::Shape {
    let mut m = egui::Mesh::default();
    let k = radius as f32;
    if k == 0.0 { for (q, c) in [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()].into_iter().zip(c) { m.colored_vertex(q, c); } m.add_triangle(0, 1, 2); m.add_triangle(0, 2, 3); return m.into(); }
    // Round corners: a fan around the middle, coloured by place.
    let at = |q: Pos2| { let (x, y) = ((q.x - r.left()) / r.width(), (q.y - r.top()) / r.height()); c[0].lerp_to_gamma(c[1], x).lerp_to_gamma(c[3].lerp_to_gamma(c[2], x), y) };
    m.colored_vertex(r.center(), at(r.center()));
    for (o, from) in [(r.right_bottom() + vec2(-k, -k), 0.0), (r.left_bottom() + vec2(k, -k), 90.0), (r.left_top() + vec2(k, k), 180.0), (r.right_top() + vec2(-k, k), 270.0f32)] {
        for i in 0..=6 { let a = (from + i as f32 * 15.0).to_radians(); let q = o + k * vec2(a.cos(), a.sin()); m.colored_vertex(q, at(q)); }
    }
    let n = m.vertices.len() as u32 - 1;
    for i in 0..n { m.add_triangle(0, 1 + i, 1 + (i + 1) % n); }
    m.into()
}
/// Solid on the left with round corners there, and clear on the right.
pub fn shade_side(r: Rect, radius: u8, c: Color32) -> egui::Shape {
    let k = radius as f32;
    let mut m = egui::Mesh::default();
    // Columns: the round corners, then the solid part, then the way out.
    let mut xs: Vec<(f32, f32)> = (0..=6).map(|i| { let x = k * i as f32 / 6.0; (x, k - (k * k - (k - x) * (k - x)).max(0.0).sqrt()) }).collect();
    xs.extend([0.42, 0.55, 0.68, 0.8, 0.9, 1.0].map(|f| (r.width() * f, 0.0)));
    for (x, cut) in &xs {
        let t = ((x / r.width() - 0.42) / 0.58).clamp(0.0, 1.0);
        let col = c.gamma_multiply(1.0 - t * t * (3.0 - 2.0 * t));
        m.colored_vertex(pos2(r.left() + x, r.top() + cut), col);
        m.colored_vertex(pos2(r.left() + x, r.bottom() - cut), col);
    }
    for i in 0..xs.len() as u32 - 1 { m.add_triangle(2 * i, 2 * i + 1, 2 * i + 2); m.add_triangle(2 * i + 1, 2 * i + 3, 2 * i + 2); }
    m.into()
}
/// The four-pointed north star, also used in the word mark.
pub fn star(p: &Painter, c: Pos2, r: f32, color: Color32) {
    // Its light, then eight facets, lit from the upper left like a compass rose.
    let mut m = egui::Mesh::default();
    m.colored_vertex(c, color.gamma_multiply(0.30));
    for i in 0..=24 { let a = i as f32 * std::f32::consts::TAU / 24.0; m.colored_vertex(c + r * 1.35 * vec2(a.cos(), a.sin()), Color32::TRANSPARENT); }
    for i in 1..=24 { m.add_triangle(0, i, i + 1); }
    p.add(m);
    let k = r * 0.17;
    let (lit, shade) = (color.lerp_to_gamma(Color32::WHITE.gamma_multiply(color.a() as f32 / 255.0), 0.34), color.lerp_to_gamma(Color32::from_rgb(0x9A, 0x5B, 0x12).gamma_multiply(color.a() as f32 / 255.0), 0.30));
    // One shape below all, so that no gaps show between the facets.
    for i in 0..4 { let a = i as f32 * std::f32::consts::FRAC_PI_2; let (d, s) = (vec2(a.sin(), -a.cos()), vec2(a.cos(), a.sin())); p.add(egui::Shape::convex_polygon(vec![c + d * r, c + (d + s) * k, c, c + (d - s) * k], color, Stroke::NONE)); }
    for i in 0..4 {
        let a = i as f32 * std::f32::consts::FRAC_PI_2;
        let (d, s) = (vec2(a.sin(), -a.cos()), vec2(a.cos(), a.sin()));
        for (side, c1) in [(-1.0, if i == 0 || i == 1 { lit } else { shade }), (1.0, if i == 0 || i == 3 { shade } else { lit })] {
            let mut t = egui::Mesh::default();
            for q in [c, c + d * r, c + (d + s * side) * k] { t.colored_vertex(q, c1); }
            t.add_triangle(0, 1, 2);
            p.add(t);
        }
    }
}
pub fn wordmark(ui: &mut Ui, p: &Palette) {
    let (r, resp) = ui.allocate_exact_size(vec2(166.0, 40.0), Sense::hover());
    star(ui.painter(), pos2(r.left() + 16.0, r.center().y), 14.0, p.star);
    ui.painter().text(pos2(r.left() + 38.0, r.center().y), Align2::LEFT_CENTER, "NorthstarClient", theme::strong(18.0), p.text);
    resp.widget_info(|| WidgetInfo::labeled(Role::Label, true, "NorthstarClient"));
}

pub fn size(b: u64) -> String { match b { 0..1000 => format!("{b} B"), 1000..1_000_000 => format!("{:.0} KB", b as f64 / 1e3), 1_000_000..1_000_000_000 => format!("{:.1} MB", b as f64 / 1e6), _ => format!("{:.2} GB", b as f64 / 1e9) } }
pub fn count(n: u64) -> String { match n { 0..1000 => n.to_string(), 1000..1_000_000 => format!("{:.1}K", n as f64 / 1e3), _ => format!("{:.1}M", n as f64 / 1e6) } }
pub fn ago(then: i64) -> String {
    let s = (northstar_core::paths::now_unix() - then).max(0);
    let u = |n: i64, w: &str| format!("{n} {w}{} ago", if n == 1 { "" } else { "s" });
    match s { 0..60 => "just now".into(), 60..3600 => u(s / 60, "minute"), 3600..86400 => u(s / 3600, "hour"), 86400..2592000 => u(s / 86400, "day"), 2592000..31536000 => u(s / 2592000, "month"), _ => u(s / 31536000, "year") }
}
pub fn span(secs: u64) -> String { match secs { 0..60 => format!("{secs} s"), 60..3600 => format!("{} min", secs / 60), _ => format!("{} h {} min", secs / 3600, secs % 3600 / 60) } }

/// Says how many items are selected, also to screen readers when the number changes.
pub fn count_label(ui: &mut Ui, p: &Palette, n: usize, text: &str) {
    let r = ui.label(if n == 0 { muted(p, text) } else { RichText::new(text).font(theme::strong(15.0)) });
    ui.ctx().accesskit_node_builder(r.id, |b| b.set_live(egui::accesskit::Live::Polite));
}
/// The selection box in the top-right corner of a card. It lies on top, so the card keeps its own click.
pub fn corner_tick(ui: &mut Ui, card: egui::Rect, on: bool, name: &str) -> bool {
    let r = egui::Rect::from_min_size(card.right_top() + vec2(-38.0, 6.0), vec2(30.0, 30.0));
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r).id_salt(name));
    c.spacing_mut().icon_width = 20.0;
    c.spacing_mut().icon_width_inner = 12.0;
    let mut v = on;
    c.put(r, egui::Checkbox::without_text(&mut v)).accessible_name(name).changed()
}
