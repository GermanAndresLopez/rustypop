//! A keyboard's keys rise, and a wave runs over them.

use super::prelude::*;

const BASE: usize = 0;
const GLOW: usize = 1;

/// The widths of the keys, row by row.
const ROWS: [&[f32]; 5] = [
    &[1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.6],
    &[1.4, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.2],
    &[1.7, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.9],
    &[2.2, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 2.4],
    &[1.2, 1.2, 1.2, 5.6, 1.2, 1.0, 1.0, 1.2],
];

pub fn build(mut b: Builder) -> Model {
    let (f, s) = (b.finish, b.shapes);
    let lying = |y| place([0.0, y, 0.0], [-FRAC_PI_2, 0.0, 0.0]);
    b.add(BASE, Material::satin(f.body), &s.block(3.1, 1.36, 0.16, 0.13, 0.04), lying(0.0));
    b.add(BASE, Material::matte(0x0a0a0c), &s.block(2.95, 1.2, 0.04, 0.08, 0.01), lying(0.075));
    let key = |rgb| Material { keys: true, ..Material::plastic(rgb) };
    for (j, row) in ROWS.iter().enumerate() {
        let unit = 2.9 / row.iter().sum::<f32>();
        let mut x = -1.45;
        for (i, w) in row.iter().enumerate() {
            let (w, last) = (w * unit, i + 1 == row.len());
            let rgb = match (j, i) {
                (0, 0) => f.light,
                (2, _) if last => f.light,
                (4, 3) => 0xf3f3f5,
                (4, _) | (_, 0) => f.dark,
                _ if last => f.dark,
                _ => 0xf3f3f5,
            };
            // The shader moves the keys: it only needs to know where each one is.
            let cap = s.block(w - 0.035, 0.195, 0.13, 0.045, 0.028).set_uv([x + w / 2.0 + 1.5, j as f32]);
            b.add(BASE, key(rgb), &cap, place([x + w / 2.0, 0.14, -0.47 + j as f32 * 0.235], [-FRAC_PI_2, 0.0, 0.0]));
            x += w;
        }
    }
    let under = if b.hologram { Material::gloss(f.light) } else { Material::glow(f.light, 1.1) };
    b.add(GLOW, under, &s.block(3.02, 1.28, 0.02, 0.12, 0.004), lying(-0.085));
    b.finish(0.78, -0.32, 1.0, pose)
}

fn pose(t: f32, nodes: &mut [Node]) {
    nodes[GLOW].visible = t > 0.4;
}
