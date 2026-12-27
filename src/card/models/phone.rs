//! A phone wakes up and sends out one ring.

use super::prelude::*;

const BODY: usize = 0;
const WAVE: usize = 1;

pub fn build(mut b: Builder) -> Model {
    let (f, s) = (b.finish, b.shapes);
    let frame = Material::satin(f.body);
    b.add(BODY, frame, &s.block(1.16, 2.38, 0.15, 0.24, 0.045), Mat4::IDENTITY);
    b.add(BODY, Material::glass(0x050507), &s.block(1.09, 2.31, 0.155, 0.21, 0.01), at(0.0, 0.0, 0.004));
    b.add(BODY, Material::matte(f.body), &s.block(1.1, 2.32, 0.02, 0.22, 0.008), at(0.0, 0.0, -0.072));
    b.add_screen(BODY, ScreenKind::Phone, &s.sheet(1.05, 2.27, 0.19), at(0.0, 0.0, 0.0835));
    for y in [0.56, 0.24] {
        b.add(BODY, frame, &s.block(0.03, 0.24, 0.06, 0.012, 0.008), at(-0.588, y, 0.0));
    }
    b.add(BODY, frame, &s.block(0.03, 0.34, 0.06, 0.012, 0.008), at(0.588, 0.42, 0.0));
    b.add(BODY, Material::gloss(f.body), &s.block(0.86, 0.3, 0.07, 0.14, 0.025), at(0.0, 0.92, -0.1));
    for x in [-0.27, 0.0, 0.27] {
        b.add(BODY, Material::metal(0xc9ccd4), &s.rod(0.1, 0.05, 0.012), place([x, 0.92, -0.14], [FRAC_PI_2, 0.0, 0.0]));
        b.add(BODY, Material::glass(0x0a0c14), &s.rod(0.075, 0.055, 0.01), place([x, 0.92, -0.143], [FRAC_PI_2, 0.0, 0.0]));
    }
    b.add_see_through(WAVE, Material::glow(f.light, 1.0), &s.ring(0.95, 0.012, TAU), Mat4::IDENTITY);
    b.finish(0.04, -0.42, 1.0, pose)
}

fn pose(t: f32, nodes: &mut [Node]) {
    let p = (t - 0.55) / 1.1;
    let k = 0.6 + 0.85 * ease_out(p);
    nodes[WAVE].visible = p > 0.0 && p < 1.0;
    nodes[WAVE].opacity = 0.8 * (1.0 - unit(p));
    nodes[WAVE].at = at(0.0, -0.1, -0.12) * Mat4::scaling(k, k, k);
}
