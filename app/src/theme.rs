//! Colours, type and spacing. A midnight sky, the same as on the website and in the game's menu. One warm accent marks the main action; a cool one marks information.
use egui::{Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Stroke, TextStyle, Visuals};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq)]
pub struct Palette {
    pub sky: Color32,
    pub rail: Color32,
    pub panel: Color32,
    pub raised: Color32,
    pub line: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub star: Color32,
    pub on_star: Color32,
    pub ice: Color32,
    pub good: Color32,
    pub warn: Color32,
    pub bad: Color32,
    pub high_contrast: bool,
}

const fn c(v: u32) -> Color32 { Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8) }

pub const NIGHT: Palette = Palette {
    sky: c(0x0B1024), rail: c(0x070B1A), panel: c(0x131B37), raised: c(0x1E2A4D), line: c(0x3A4874), text: c(0xEDF1FA), muted: c(0xADB8D4),
    star: c(0xF4BC5E), on_star: c(0x22180A), ice: c(0x8CCBD8), good: c(0x8FD19E), warn: c(0xF2C879), bad: c(0xF59A8C), high_contrast: false,
};
pub const CONTRAST: Palette = Palette {
    sky: c(0x000000), rail: c(0x000000), panel: c(0x000000), raised: c(0x1A1A1A), line: c(0xFFFFFF), text: c(0xFFFFFF), muted: c(0xE6E6E6),
    star: c(0xFFD34D), on_star: c(0x000000), ice: c(0x7FEBFF), good: c(0x7CFF9B), warn: c(0xFFE08A), bad: c(0xFFB3A7), high_contrast: true,
};

pub const TITLE: &str = "title";
pub const DISPLAY: &str = "display";
pub const RADIUS: u8 = 8;

pub fn title() -> TextStyle { TextStyle::Name(TITLE.into()) }
pub fn display() -> TextStyle { TextStyle::Name(DISPLAY.into()) }

/// Segoe UI ships with every supported Windows, so nothing has to be bundled. egui's font is the fallback.
pub fn fonts(ctx: &Context) {
    let mut f = FontDefinitions::default();
    let dir = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("Fonts");
    let mut strong = f.families[&FontFamily::Proportional].clone();
    for (name, file) in [("ui", "segoeui.ttf"), ("strong", "seguisb.ttf"), ("mono", "consola.ttf")] {
        let Ok(b) = std::fs::read(dir.join(file)) else { continue };
        f.font_data.insert(name.into(), Arc::new(FontData::from_owned(b)));
        match name {
            "ui" => f.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, name.into()),
            "strong" => strong.insert(0, name.into()),
            _ => f.families.get_mut(&FontFamily::Monospace).unwrap().insert(0, name.into()),
        }
    }
    f.families.insert(FontFamily::Name("strong".into()), strong);
    ctx.set_fonts(f);
}
pub fn strong(size: f32) -> FontId { FontId::new(size, FontFamily::Name("strong".into())) }

pub fn apply(ctx: &Context, p: &Palette, reduced_motion: bool, scale: f32) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_zoom_factor(scale);
    let mut v = Visuals::dark();
    let r = CornerRadius::same(RADIUS);
    v.override_text_color = Some(p.text);
    v.weak_text_color = Some(p.muted);
    v.panel_fill = p.sky;
    v.window_fill = p.panel;
    v.window_stroke = Stroke::new(1.0, p.line);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = r;
    v.extreme_bg_color = p.rail;
    v.text_edit_bg_color = Some(p.rail);
    v.faint_bg_color = p.panel;
    v.hyperlink_color = p.ice;
    v.warn_fg_color = p.warn;
    v.error_fg_color = p.bad;
    v.selection.bg_fill = if p.high_contrast { c(0x6B5400) } else { c(0x4A4024) };
    v.selection.stroke = Stroke::new(1.0, p.star);
    v.slider_trailing_fill = true;
    v.disabled_alpha = 0.6;
    let w = &mut v.widgets;
    for (s, fill, line) in [(&mut w.noninteractive, p.panel, p.line), (&mut w.inactive, p.raised, p.line), (&mut w.hovered, p.raised, p.muted), (&mut w.active, p.raised, p.star), (&mut w.open, p.raised, p.ice)] {
        s.bg_fill = fill;
        s.weak_bg_fill = fill;
        s.bg_stroke = Stroke::new(1.0, line);
        s.fg_stroke = Stroke::new(1.5, p.text);
        s.corner_radius = r;
        s.expansion = 0.0;
    }
    // egui shows keyboard focus with the "active" style, so this doubles as the focus ring.
    w.active.bg_stroke = Stroke::new(2.0, p.star);
    ctx.all_styles_mut(|s| {
        s.visuals = v.clone();
        s.animation_time = if reduced_motion { 0.0 } else { 0.12 };
        s.spacing.item_spacing = egui::vec2(10.0, 8.0);
        s.spacing.button_padding = egui::vec2(14.0, 7.0);
        s.spacing.interact_size = egui::vec2(40.0, 34.0);
        s.spacing.combo_width = 180.0;
        s.spacing.slider_width = 220.0;
        s.spacing.icon_width = 20.0;
        s.spacing.window_margin = Margin::same(22);
        s.spacing.menu_margin = Margin::same(8);
        s.text_styles = [
            (TextStyle::Small, FontId::proportional(13.0)),
            (TextStyle::Body, FontId::proportional(15.0)),
            (TextStyle::Button, FontId::proportional(15.0)),
            (TextStyle::Monospace, FontId::monospace(13.5)),
            (TextStyle::Heading, strong(25.0)),
            (title(), strong(17.0)),
            (display(), strong(34.0)),
        ]
        .into();
    });
}

/// WCAG contrast ratio, used by the tests to keep the palette readable.
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let lum = |c: Color32| {
        let f = |v: u8| { let v = v as f32 / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}
