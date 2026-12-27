//! Any other device: a plug goes into its round base, and the base lights up.

use super::prelude::*;

const BASE: usize = 0;
const PLUG: usize = 1;
const RING: usize = 2;
const WAVE: usize = 3;

/// The second at which the plug is in.
const LANDS: f32 = 0.72;

pub fn build(mut b: Builder) -> Model {
    let (f, s) = (b.finish, b.shapes);
    let flat = |y| place([0.0, y, 0.0], [FRAC_PI_2, 0.0, 0.0]);
    b.add(BASE, Material::satin(f.body), &s.soft_lathe(&[[0.0, -0.96], [0.86, -0.96], [0.98, -0.9], [1.02, -0.78], [0.98, -0.66], [0.9, -0.62], [0.0, -0.62]]), Mat4::IDENTITY);
    b.add(BASE, Material::gloss(0x0d0d11), &s.rod(0.8, 0.03, 0.01), at(0.0, -0.61, 0.0));
    b.add(BASE, Material::matte(0x000000), &s.block(0.5, 0.2, 0.012, 0.09, 0.003), place([0.0, -0.592, 0.0], [-FRAC_PI_2, 0.0, 0.0]));
    b.add(RING, Material::glow(f.light, 1.3), &s.ring(0.8, 0.016, TAU), flat(-0.6));
    b.add(PLUG, Material::metal(0xdfe2ea), &s.block(0.42, 0.44, 0.13, 0.05, 0.02), at(0.0, -0.36, 0.0));
    b.add(PLUG, Material::satin(f.body), &s.block(0.66, 0.78, 0.34, 0.14, 0.06), at(0.0, 0.2, 0.0));
    b.add(PLUG, Material::gloss(f.dark), &s.block(0.36, 0.4, 0.35, 0.08, 0.008), at(0.0, 0.2, 0.0));
    b.add(PLUG, Material::rubber(f.dark), &s.soft_lathe(&[[0.0, 0.56], [0.13, 0.56], [0.11, 0.7], [0.08, 0.86], [0.0, 0.86]]), Mat4::IDENTITY);
    b.add(PLUG, Material::fabric(f.dark, 60.0, 3.0), &s.tube(&[[0.0, 0.8, 0.0], [0.0, 1.05, 0.0], [0.1, 1.3, -0.05], [0.4, 1.42, -0.12], [0.78, 1.36, -0.2]], 0.055, true), Mat4::IDENTITY);
    b.add_see_through(WAVE, Material::glow(f.light, 1.0), &s.ring(1.0, 0.01, TAU), Mat4::IDENTITY);
    b.finish(0.3, -0.5, 1.0, pose)
}

fn pose(t: f32, nodes: &mut [Node]) {
    let fall = unit((t - 0.5) / 0.22).powi(2);
    let since = (t - LANDS).max(0.0);
    let bounce = 0.03 * (-since * 9.0).exp() * (since * 34.0).sin();
    nodes[PLUG].at = at(0.0, 0.5 * (1.0 - fall) - 0.14 * fall + bounce, 0.0);
    nodes[RING].visible = t > LANDS;
    nodes[RING].power = 0.4 + 0.6 * unit(since * 2.0) + 0.5 * (-since * 3.0).exp();
    let p = since / 0.9;
    let k = 0.82 + 0.4 * ease_out(p);
    nodes[WAVE].visible = p > 0.0 && p < 1.0;
    nodes[WAVE].opacity = 1.0 - unit(p);
    nodes[WAVE].at = place([0.0, -0.6, 0.0], [FRAC_PI_2, 0.0, 0.0]) * Mat4::scaling(k, k, k);
}
