//! A printer lights its lamp and lets a printed page out.

use super::prelude::*;

const BODY: usize = 0;
const LED: usize = 1;
const PAGE: usize = 2;

pub fn build(mut b: Builder) -> Model {
    let (f, s) = (b.finish, b.shapes);
    let lying = |x, y, z| place([x, y, z], [-FRAC_PI_2, 0.0, 0.0]);
    let paper = Material::matte(0xf7f7f4);
    // Two halves with the slot between them, and a dark heart that is seen through it.
    b.add(BODY, Material::satin(f.body), &s.block(2.5, 1.6, 0.5, 0.2, 0.06), lying(0.0, 0.3, 0.0));
    b.add(BODY, Material::satin(f.body), &s.block(2.5, 1.6, 0.36, 0.2, 0.05), lying(0.0, -0.36, 0.0));
    b.add(BODY, Material::matte(0x08080a), &s.block(2.36, 1.44, 0.4, 0.16, 0.02), lying(0.0, -0.06, -0.03));
    b.add(BODY, Material::gloss(f.dark), &s.block(2.1, 0.86, 0.03, 0.12, 0.01), lying(0.0, 0.555, 0.16));
    b.add(BODY, Material::satin(f.dark), &s.block(1.7, 0.6, 0.05, 0.1, 0.015), lying(0.0, -0.2, 0.96));
    b.add(BODY, Material::rubber(f.dark), &s.block(2.2, 1.3, 0.05, 0.14, 0.01), lying(0.0, -0.56, 0.0));
    // The paper that waits at the back.
    b.add(BODY, Material::satin(f.dark), &s.block(1.8, 0.62, 0.05, 0.08, 0.015), place([0.0, 0.78, -0.68], [-0.3, 0.0, 0.0]));
    b.add(BODY, paper, &s.block(1.46, 0.9, 0.03, 0.02, 0.004), place([0.0, 0.9, -0.66], [-0.3, 0.0, 0.0]));
    b.add(LED, Material::glow(f.light, 1.4), &s.rod(0.045, 0.012, 0.003), at(0.82, 0.572, 0.34));
    b.add(PAGE, paper, &s.block(1.4, 1.1, 0.014, 0.02, 0.003), lying(0.0, 0.0, 0.0));
    b.add(PAGE, Material::matte(f.light), &s.block(0.5, 0.2, 0.004, 0.03, 0.001), lying(-0.36, 0.009, 0.34));
    for (i, w) in [1.1, 1.1, 0.7].into_iter().enumerate() {
        b.add(PAGE, Material::matte(0x8b8d96), &s.block(w, 0.035, 0.004, 0.01, 0.001), lying(-0.61 + w / 2.0, 0.009, 0.14 - i as f32 * 0.1));
    }
    b.finish(0.42, -0.5, 1.0, pose)
}

fn pose(t: f32, nodes: &mut [Node]) {
    nodes[LED].visible = t > 0.3;
    // In three pulls, as printers do.
    let out: f32 = (0..3).map(|i| ease_in_out((t - 0.5 - i as f32 * 0.36) / 0.3)).sum::<f32>() / 3.0;
    nodes[PAGE].at = at(0.0, -0.13, 0.02 + 0.76 * out);
}
