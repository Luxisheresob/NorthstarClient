// The NorthstarClient mark, drawn in code. Also included by build.rs to make the .ico file.

/// RGBA pixels: a midnight tile with a four-pointed amber star and one small companion star.
pub fn icon_rgba(size: usize) -> Vec<u8> {
    const SS: usize = 4;
    let mut out = Vec::with_capacity(size * size * 4);
    let n = (size * SS) as f32;
    for py in 0..size {
        for px in 0..size {
            let mut acc = [0f32; 4];
            for s in 0..SS * SS {
                let x = ((px * SS + s % SS) as f32 + 0.5) / n * 2.0 - 1.0;
                let y = ((py * SS + s / SS) as f32 + 0.5) / n * 2.0 - 1.0;
                let c = sample(x, y);
                for i in 0..3 {
                    acc[i] += c[i] * c[3];
                }
                acc[3] += c[3];
            }
            let a = acc[3].max(1e-6);
            for v in &acc[..3] {
                out.push((v / a).round() as u8);
            }
            out.push((acc[3] / (SS * SS) as f32 * 255.0).round() as u8);
        }
    }
    out
}

fn sample(x: f32, y: f32) -> [f32; 4] {
    // Rounded tile
    let (qx, qy) = ((x.abs() - 0.52).max(0.0), (y.abs() - 0.52).max(0.0));
    if (qx * qx + qy * qy).sqrt() > 0.46 {
        return [0.0; 4];
    }
    let star = |cx: f32, cy: f32, r: f32| (((x - cx) / r).abs().powf(0.56) + ((y - cy) / r).abs().powf(0.56)) < 1.0;
    if star(-0.08, 0.08, 0.80) {
        // Facets: light falls from the upper left, like on a compass rose.
        let (dx, dy) = (x + 0.08, y - 0.08);
        let lit = (dx < 0.0) == (dx.abs() < dy.abs()) && dy < 0.0 || dy >= 0.0 && (dx < 0.0) != (dx.abs() < dy.abs());
        return if lit { [255.0, 209.0, 122.0, 1.0] } else { [226.0, 158.0, 44.0, 1.0] };
    }
    if star(0.56, -0.56, 0.26) {
        return [159.0, 211.0, 222.0, 1.0];
    }
    // Night, lighter above, with the star's light in it.
    let v = (y + 1.0) / 2.0;
    let d = ((x + 0.08).powi(2) + (y - 0.08).powi(2)).sqrt();
    let g = (1.0 - d / 0.95).max(0.0).powi(2) * 0.42;
    let night = |a: f32, b: f32, glow: f32| { let c = a + (b - a) * v; c + (glow - c) * g };
    [night(44.0, 12.0, 214.0), night(58.0, 17.0, 160.0), night(128.0, 42.0, 110.0), 1.0]
}
