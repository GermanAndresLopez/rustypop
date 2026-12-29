//! A scanner with its lid open: the light runs along under the page's place and back.

use super::prelude::*;

const BODY: usize = 0;
const LID: usize = 1;
const LIGHT: usize = 2;
const LED: usize = 3;

pub fn build(mut b: Builder) -> Model {
    let (f, s) = (b.finish, b.shapes);
    let lying = |x, y, z| place([x, y, z], [-FRAC_PI_2, 0.0, 0.0]);
    b.add(BODY, Material::satin(f.body), &s.block(2.7, 2.0, 0.32, 0.16, 0.05), lying(0.0, 0.0, 0.0));
    b.add(BODY, Material::gloss(0x0b0c10), &s.block(2.2, 1.56, 0.02, 0.05, 0.005), lying(0.1, 0.158, -0.08));
    b.add(BODY, Material::rubber(f.dark), &s.block(2.5, 1.8, 0.06, 0.12, 0.01), lying(0.0, -0.18, 0.0));
    for x in [-0.95, -0.75, -0.55] {
        b.add(BODY, Material::gloss(f.dark), &s.rod(0.055, 0.03, 0.01), at(x, 0.165, 0.85));
    }
    b.add(LED, Material::glow(f.light, 1.4), &s.rod(0.03, 0.02, 0.004), at(-0.3, 0.165, 0.85));
    b.add(LIGHT, Material::glow(f.light, 1.7), &s.block(0.07, 1.5, 0.012, 0.02, 0.004), lying(0.0, 0.17, -0.08));
    // About the hinge at the back.
    b.add(LID, Material::satin(f.body), &s.block(2.7, 1.8, 0.14, 0.16, 0.05), lying(0.0, 0.08, 0.92));
    b.add(LID, Material::matte(0xf4f4f1), &s.block(2.3, 1.5, 0.03, 0.05, 0.008), lying(0.1, 0.0, 0.92));
    b.finish(0.5, -0.5, 1.0, pose)
}

fn pose(t: f32, nodes: &mut [Node]) {
    let open = 1.28 * settle(t - 0.05, 0.85, 7.0);
    nodes[LID].at = place([0.0, 0.18, -0.95], [-open, 0.0, 0.0]);
    nodes[LED].visible = t > 0.4;
    let there = ease_in_out((t - 0.6) / 1.0) - ease_in_out((t - 1.7) / 1.0) + 0.5 * ease_in_out((t - 2.8) / 0.7);
    nodes[LIGHT].visible = t > 0.5;
    nodes[LIGHT].at = at(-0.92 + 2.04 * there, 0.0, 0.0);
}
