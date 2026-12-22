//! Painted night landscapes, made from a number. Each profile keeps its own; worlds, servers and projects without a picture get a small one.
use egui::{Color32, ColorImage, Context, Id, TextureHandle, TextureOptions};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    /// Wide, with the land to the right, so that text can stand on the left.
    Wide,
    /// A small tile: sky, moon and hills.
    Tile,
    /// Only a coloured sky, as a background for a letter or an icon.
    Sky,
}
impl Kind { fn size(self) -> (usize, usize) { match self { Kind::Wide => (1380, 400), Kind::Tile => (132, 132), Kind::Sky => (96, 96) } } }

/// Top of the sky, horizon, light in the sky, and the land in front.
const MOODS: [[u32; 4]; 7] = [
    [0x101A45, 0x3E63A8, 0x79A8F0, 0x0A1430], // clear blue night
    [0x1C1547, 0x8A4F9E, 0xD08BE0, 0x140F30], // violet dusk
    [0x0C2342, 0x2E8C8F, 0x74E0C4, 0x07202B], // northern lights
    [0x261A4C, 0xD0787A, 0xF7B08A, 0x1B1230], // rose dusk
    [0x14224F, 0xC79A66, 0xFFD592, 0x131831], // first light
    [0x0E1F3F, 0x4A8FB8, 0xA6E0F2, 0x0B1C2C], // frost
    [0x17173F, 0x5A5FC0, 0xA3A2FF, 0x0E0F2C], // indigo
];

struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Self { let s = seed.wrapping_add(0x9E37_79B9_7F4A_7C15); let s = (s ^ s >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9); let mut r = Rng((s ^ s >> 27).max(1)); for _ in 0..12 { r.next(); } r }
    fn next(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 40) as f32 / (1u64 << 24) as f32 }
}

/// The same text always gives the same picture.
pub fn seed(t: &str) -> u64 { t.bytes().fold(0xCBF2_9CE4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01B3)) }

type C = [f32; 3];
fn rgb(v: u32) -> C { [(v >> 16 & 255) as f32, (v >> 8 & 255) as f32, (v & 255) as f32] }
fn mix(a: C, b: C, t: f32) -> C { let t = t.clamp(0.0, 1.0); [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t] }
fn smooth(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
fn hash(n: i32, seed: u64) -> f32 { let mut h = (n as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ seed; h ^= h >> 31; h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9); h ^= h >> 29; (h >> 40) as f32 / (1u64 << 24) as f32 }
fn noise(x: f32, seed: u64) -> f32 { let i = x.floor(); let t = smooth(x - i); hash(i as i32, seed) * (1.0 - t) + hash(i as i32 + 1, seed) * t }

pub fn paint(seed: u64, kind: Kind) -> ColorImage {
    let (w, h) = kind.size();
    let (wf, hf) = (w as f32, h as f32);
    let mut g = Rng::new(seed);
    let [top, low, light, front] = MOODS[(g.next() * MOODS.len() as f32) as usize % MOODS.len()].map(rgb);
    let wave = g.next() * 6.0;
    // The sky, with one soft band of light across it.
    let mut px: Vec<C> = Vec::with_capacity(w * h);
    for y in 0..h {
        let v = y as f32 / hf;
        let sky = mix(top, low, smooth(v / 0.9).powf(1.5));
        for x in 0..w {
            let u = x as f32 / wf;
            let band = v - 0.34 - 0.13 * (u * 4.2 + wave).sin() - 0.05 * (u * 11.0 + wave * 2.0).sin();
            let rays = 0.65 + 0.35 * noise(u * if kind == Kind::Wide { 46.0 } else { 14.0 }, seed);
            let glow = if band < 0.0 { (-(band * band) / 0.030).exp() * rays } else { (-(band * band) / 0.004).exp() };
            px.push(mix(sky, light, glow * 0.27));
        }
    }
    let add = |px: &mut Vec<C>, x: f32, y: f32, c: C, a: f32| { if x >= 0.0 && y >= 0.0 && x < wf && y < hf { let p = &mut px[y as usize * w + x as usize]; *p = mix(*p, c, a); } };
    // Stars, a few of them with rays.
    let white = [250.0, 250.0, 255.0];
    for i in 0..match kind { Kind::Wide => 260, Kind::Tile => 16, Kind::Sky => 12 } {
        let (x, y, a) = (g.next() * wf, g.next() * hf * 0.72, 0.3 + 0.7 * g.next());
        let a = a * (1.0 - 0.7 * y / hf);
        add(&mut px, x, y, white, a);
        for (dx, dy) in [(1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] { add(&mut px, x + dx, y + dy, white, a * 0.55); }
        if kind == Kind::Wide && i % 16 == 0 { for d in 1..9 { let (d, a) = (d as f32, a * 0.6 * (1.0 - d as f32 / 9.0)); for (dx, dy) in [(d, 0.0), (-d, 0.0), (0.0, d), (0.0, -d)] { add(&mut px, x + dx, y + dy, white, a); } } }
    }
    if kind != Kind::Sky {
        // A square moon with its light around it.
        let (mx, my, mr) = if kind == Kind::Wide { (wf * (0.925 + 0.02 * g.next()), hf * 0.27, 19.0) } else { (wf * (0.26 + 0.48 * g.next()), hf * 0.27, 11.0) };
        let moon = [255.0, 244.0, 214.0];
        let reach = mr * 6.0;
        for y in (my - reach).max(0.0) as usize..((my + reach) as usize).min(h) { for x in (mx - reach).max(0.0) as usize..((mx + reach) as usize).min(w) {
            let (dx, dy) = (x as f32 + 0.5 - mx, y as f32 + 0.5 - my);
            let p = &mut px[y * w + x];
            if dx.abs() < mr && dy.abs() < mr { *p = mix(moon, light, if (dx > mr * 0.2 && dx < mr * 0.65 && dy > -mr * 0.4 && dy < mr * 0.1) || (dx < -mr * 0.25 && dx > -mr * 0.65 && dy > mr * 0.2 && dy < mr * 0.6) { 0.3 } else { 0.0 }); }
            else { let d = ((dx.abs() - mr).max(0.0).hypot((dy.abs() - mr).max(0.0))) / (reach - mr); *p = mix(*p, moon, 0.5 * (1.0 - d.min(1.0)).powi(3)); }
        } }
        // Hills made of blocks, the far ones pale. The nearest carries trees and a lit window.
        let layers = if kind == Kind::Wide { 4 } else { 3 };
        for l in 0..layers {
            let near = l as f32 / (layers - 1) as f32;
            let block = if kind == Kind::Wide { 7.0 + 7.0 * near } else { 6.0 + 4.0 * near };
            let s = seed.rotate_left(9 * l + 7);
            let (base, tall, wide) = (0.56 + 0.26 * near, 0.30 - 0.14 * near, if kind == Kind::Wide { 190.0 - 40.0 * near } else { 62.0 });
            let ground = |col: i32| -> f32 {
                let x = col as f32 * block;
                let n = 0.72 * noise(x / wide + 3.0, s) + 0.28 * noise(x / wide * 3.1, s ^ 77);
                let v = base - tall * (n - 0.35) - if kind == Kind::Wide { 0.06 * smooth(x / wf) } else { 0.0 };
                (v * hf / block).round() * block
            };
            let body = mix(mix(low, front, 0.42 + 0.58 * near), [0.0; 3], 0.10 * near);
            let edge = mix(body, light, 0.34 - 0.16 * near);
            for x in 0..w {
                let col = (x as f32 / block).floor() as i32;
                let y0 = ground(col);
                for y in y0.max(0.0) as usize..h {
                    let d = y as f32 - y0;
                    let row = (d / block) as i32;
                    let grain = (hash(col * 131 + row * 17, s) - 0.5) * 9.0 * (0.4 + near);
                    let mist = (1.0 - near) * smooth(d / (hf * 0.34)) * 0.45;
                    let c = mix(if d < block * 0.5 { edge } else { body }, low, mist);
                    px[y * w + x] = [c[0] + grain, c[1] + grain, c[2] + grain];
                }
            }
            if l + 1 < layers.max(3) && l > 0 || l + 1 == layers {
                let step = (block / 2.0).max(3.0);
                let count = match (kind, l + 1 == layers) { (Kind::Wide, true) => 15, (Kind::Wide, false) => 20, (_, true) => 2, _ => 0 };
                let leaf = mix(body, front, 0.55);
                let bright = mix(leaf, light, 0.16);
                for _ in 0..count {
                    let col = (g.next() * wf / block) as i32;
                    let (cx, foot) = ((col as f32 + 0.5) * block, ground(col));
                    let rows = 5 + (g.next() * 4.0) as i32;
                    for r in 0..rows {
                        // Wider towards the ground, in steps, as a tree of blocks is.
                        let half = ((r / 2 + 1 + (r % 2)) as f32 * step * 0.62).max(step * 0.5);
                        let y1 = foot - (rows - r) as f32 * step - step;
                        for yy in 0..step as i32 { let mut x = -half; while x < half { add(&mut px, cx + x, y1 + yy as f32, if x < 0.0 { bright } else { leaf }, 1.0); x += 1.0; } }
                    }
                    for yy in 0..step as i32 * 2 { for xx in -1..=1 { add(&mut px, cx + xx as f32, foot - step + yy as f32 * 0.5, leaf, 1.0); } }
                }
            }
            if l + 1 == layers && kind == Kind::Wide {
                // Somebody is at home.
                let col = ((0.66 + 0.26 * g.next()) * wf / block) as i32;
                let foot = (0..5).map(|k| ground(col + k)).fold(f32::MAX, f32::min) + block;
                let (x0, wall, roof) = (col as f32 * block, mix(front, [70.0, 48.0, 40.0], 0.5), mix(front, [0.0; 3], 0.35));
                let fill = |px: &mut Vec<C>, x: f32, y: f32, ww: f32, hh: f32, c: C| for yy in 0..hh as i32 { for xx in 0..ww as i32 { add(px, x + xx as f32, y + yy as f32, c, 1.0); } };
                fill(&mut px, x0, foot - 3.0 * block, 5.0 * block, 3.0 * block, wall);
                for r in 0..3 { let r = r as f32; fill(&mut px, x0 - block * (0.5 - r), foot - (3.6 + r * 0.6) * block, block * (6.0 - 2.0 * r), block * 0.65, roof); }
                let amber = [255.0, 205.0, 112.0];
                for k in [1.0, 3.2] { fill(&mut px, x0 + k * block, foot - 2.2 * block, block * 0.9, block * 0.9, amber); }
                let (gx, gy, reach) = (x0 + 2.5 * block, foot - 1.7 * block, 6.5 * block);
                for y in (gy - reach).max(0.0) as usize..((gy + reach) as usize).min(h) { for x in (gx - reach).max(0.0) as usize..((gx + reach) as usize).min(w) {
                    let d = (x as f32 - gx).hypot(y as f32 - gy) / reach;
                    let p = &mut px[y * w + x]; *p = mix(*p, amber, 0.24 * (1.0 - d.min(1.0)).powi(2));
                } }
            }
        }
    }
    // A little uneven, so that the dark gradients show no steps.
    let pixels = px.iter().enumerate().map(|(i, c)| { let n = hash(i as i32, seed ^ 5) - 0.5; Color32::from_rgb((c[0] + n) as u8, (c[1] + n) as u8, (c[2] + n) as u8) }).collect();
    ColorImage::new([w, h], pixels)
}

/// Painted when it is first needed, then kept.
pub fn picture(ctx: &Context, seed: u64, kind: Kind) -> TextureHandle {
    let id = Id::unique(("scene", seed, kind));
    if let Some(t) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) { return t; }
    let t = ctx.load_texture(format!("scene-{seed:x}-{kind:?}"), paint(seed, kind), TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}
/// Fills the whole area and cuts off what does not fit. The right-hand side stays.
pub fn show(ui: &egui::Ui, r: egui::Rect, radius: u8, seed: u64, kind: Kind) { ui.painter().add(shape(ui, r, radius, seed, kind)); }
pub fn shape(ui: &egui::Ui, r: egui::Rect, radius: u8, seed: u64, kind: Kind) -> egui::Shape {
    let t = picture(ui.ctx(), seed, kind);
    let s = t.resolution_vec2();
    let k = (r.width() / s.x).max(r.height() / s.y);
    let part = egui::vec2(r.width() / s.x / k, r.height() / s.y / k);
    let uv = egui::Rect::from_min_max(egui::pos2(1.0 - part.x, 0.4 * (1.0 - part.y)), egui::pos2(1.0, 0.4 + 0.6 * part.y));
    egui::epaint::RectShape::filled(r, radius, Color32::WHITE).with_texture(t.id(), uv).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_picture_is_kept_and_differs_between_profiles() {
        for k in [Kind::Wide, Kind::Tile, Kind::Sky] {
            assert_eq!(paint(7, k).as_raw(), paint(7, k).as_raw());
            assert_ne!(paint(7, k).as_raw(), paint(8, k).as_raw());
        }
        assert_ne!(seed("Harbour"), seed("harbour"));
        // Any number has to work.
        for s in [0, 1, u64::MAX, 0x9E37_79B9_7F4A_7C15] { paint(s, Kind::Tile); }
        let t = std::time::Instant::now();
        paint(3, Kind::Wide);
        assert!(t.elapsed().as_millis() < 400, "painting took {:?}", t.elapsed());
    }
}
