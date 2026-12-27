//! A headset unfolds, settles on its size, and its rings pulse.

use super::prelude::*;

const BAND: usize = 0;
const ARMS: [usize; 2] = [1, 2];
const CUPS: [usize; 2] = [3, 4];
const RINGS: [usize; 2] = [5, 6];

pub fn build(mut b: Builder) -> Model {
    let (f, s) = (b.finish, b.shapes);
    let (plastic, metal) = (Material::plastic(f.body), Material::metal(0xd8dbe3));
    b.add(BAND, plastic, &s.ring(1.02, 0.05, PI), at(0.0, 0.2, 0.0) * Mat4::scaling(1.0, 1.02, 3.1));
    b.add(BAND, Material::fabric(f.dark, 26.0, 6.0), &s.ring(0.945, 0.062, PI * 0.72), place([0.0, 0.2, 0.0], [0.0, 0.0, PI * 0.14]) * Mat4::scaling(1.0, 1.02, 2.5));
    for (i, d) in [-1.0, 1.0].into_iter().enumerate() {
        b.add(ARMS[i], metal, &s.rod(0.036, 0.4, 0.01), at(0.0, 0.13, 0.0));
        b.add(ARMS[i], plastic, &s.block(0.12, 0.16, 0.3, 0.05, 0.03), at(0.0, 0.02, 0.0));
        let cup = CUPS[i];
        let on_side = |x: f32| place([d * x, 0.0, 0.0], [0.0, 0.0, FRAC_PI_2]);
        b.add(cup, Material::satin(f.body), &s.stone(0.84, 0.36, 0.98, 0.5, 0.94), place([d * 0.09, 0.0, 0.0], [0.0, 0.0, -d * FRAC_PI_2]));
        b.add(cup, Material::fabric(f.dark, 26.0, 6.0), &s.ring(0.31, 0.135, TAU), place([-d * 0.13, 0.0, 0.0], [0.0, FRAC_PI_2, 0.0]) * Mat4::scaling(1.13, 0.98, 1.05));
        b.add(cup, Material::fabric(0x0c0c0e, 8.0, 8.0), &s.rod(0.3, 0.03, 0.01), on_side(-0.08));
        b.add(cup, Material { roughness: 0.2, ..Material::satin(f.body) }, &s.rod(0.3, 0.03, 0.012), on_side(0.262) * Mat4::scaling(1.0, 1.0, 1.16));
        if d > 0.0 {
            b.add(cup, metal, &s.rod(0.055, 0.09, 0.015), at(0.09, 0.47, 0.1));
            b.add(cup, metal, &s.block(0.12, 0.045, 0.05, 0.02, 0.01), at(0.09, 0.455, -0.14));
        }
        b.add(RINGS[i], Material::glow(f.light, 1.0), &s.ring(0.32, 0.012, TAU), place([d * 0.268, 0.0, 0.0], [0.0, FRAC_PI_2, 0.0]) * Mat4::scaling(1.15, 1.0, 1.0));
    }
    b.finish(0.12, -0.68, 1.0, pose)
}

fn pose(t: f32, nodes: &mut [Node]) {
    let e = settle(t - 0.3, 0.8, 6.5);
    for (i, d) in [-1.0, 1.0].into_iter().enumerate() {
        let arm = place([d * (1.02 + 0.02 * e), 0.2 - 0.2 * e, 0.0], [0.0, 0.0, -d * 0.06 * e]);
        let cup = arm * place([0.0, -0.34, 0.0], [0.0, d * (1.0 - e) * 1.35, 0.0]);
        nodes[ARMS[i]].at = arm;
        nodes[CUPS[i]].at = cup;
        let ring = &mut nodes[RINGS[i]];
        ring.at = cup;
        ring.visible = t > 1.0;
        ring.power = 1.05 + 0.35 * (t * 3.0).sin();
    }
}
