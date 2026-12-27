//! The logo, drawn by code: a card with a device's dot on a rounded square. `build.rs` uses this file too, for the icon of the exe.

/// How far a point is outside of a rounded rectangle around (cx, cy).
fn rounded(x: f32, y: f32, cx: f32, cy: f32, w: f32, h: f32, r: f32) -> f32 {
    let (dx, dy) = ((x - cx).abs() - w + r, (y - cy).abs() - h + r);
    dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r
}

/// `size` by `size` pixels: blue, green, red, alpha, premultiplied.
pub fn pixels(size: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(size * size * 4);
    let edge = 1.0 / size as f32;
    for py in 0..size {
        for px in 0..size {
            let (x, y) = ((px as f32 + 0.5) * edge, (py as f32 + 0.5) * edge);
            let mut c = [0.0f32; 4];
            let mut over = |distance: f32, color: [f32; 3], strength: f32| {
                let a = (0.5 - distance / edge).clamp(0.0, 1.0) * strength;
                for i in 0..3 {
                    c[i] = color[i] * a + c[i] * (1.0 - a);
                }
                c[3] = a + c[3] * (1.0 - a);
            };
            let t = (x + y) / 2.0;
            let mix = |a: f32, b: f32| a + (b - a) * t;
            over(rounded(x, y, 0.5, 0.5, 0.47, 0.47, 0.23), [mix(0.30, 0.55), mix(0.52, 0.36), mix(0.98, 0.93)], 1.0);
            over(rounded(x, y, 0.5, 0.55, 0.33, 0.19, 0.11), [1.0, 1.0, 1.0], 1.0);
            over((x - 0.35).hypot(y - 0.55) - 0.095, [mix(0.98, 0.96), mix(0.45, 0.38), mix(0.35, 0.32)], 1.0);
            over(rounded(x, y, 0.62, 0.505, 0.115, 0.03, 0.03), [0.2, 0.22, 0.34], 1.0);
            over(rounded(x, y, 0.58, 0.605, 0.075, 0.025, 0.025), [0.2, 0.22, 0.34], 0.5);
            out.extend([c[2], c[1], c[0], c[3]].map(|v| (v * 255.0).round() as u8));
        }
    }
    out
}
