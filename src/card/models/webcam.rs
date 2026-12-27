//! A webcam looks up, opens its shutter and lights its lamp.

use super::prelude::*;

const STAND: usize = 0;
const HEAD: usize = 1;
const LED: usize = 2;
const BLADES: usize = 3;
const BLADE_COUNT: usize = 7;

pub fn build(mut b: Builder) -> Model {
    let (f, s) = (b.finish, b.shapes);
    let (up, dark) = ([FRAC_PI_2, 0.0, 0.0], Material::plastic(f.dark));
    b.add(HEAD, Material::satin(f.body), &s.stone(2.2, 0.86, 0.72, 0.42, 0.5), Mat4::IDENTITY);
    b.add(HEAD, Material::gloss(0x0a0a0d), &s.block(1.86, 0.62, 0.05, 0.29, 0.02), at(0.0, 0.0, 0.345));
    let mount = s.soft_lathe(&[[0.34, 0.0], [0.34, 0.06], [0.31, 0.09], [0.285, 0.08], [0.25, 0.02], [0.2, -0.02], [0.0, -0.03]]);
    b.add(HEAD, Material::metal(0xcdd0d8), &mount, place([0.0, 0.0, 0.36], up));
    b.add(HEAD, Material::matte(0x15151a), &s.ring(0.2, 0.016, TAU), at(0.0, 0.0, 0.372));
    b.add(HEAD, Material::glass(0x1d2a78), &s.stone(0.38, 0.14, 0.38, 1.0, 1.0), place([0.0, 0.0, 0.36], up));
    for i in 0..6 {
        b.add(HEAD, Material::matte(0x000000), &s.rod(0.013, 0.01, 0.002), place([-0.72 + i as f32 * 0.05, 0.0, 0.374], up));
    }
    for i in 0..BLADE_COUNT {
        b.add(BLADES + i, Material::satin(0x5b5e68), &s.block(0.3, 0.3, 0.008, 0.03, 0.002), Mat4::IDENTITY);
    }
    b.add(LED, Material::glow(0x4dff8e, 1.5), &s.rod(0.03, 0.01, 0.002), place([0.6, 0.0, 0.374], up));
    b.add(STAND, Material::metal(0xcdd0d8), &s.rod(0.06, 0.26, 0.01), at(0.0, -0.24, -0.03));
    b.add(STAND, dark, &s.block(0.86, 0.14, 0.62, 0.06, 0.04), at(0.0, -0.42, 0.0));
    b.add(STAND, dark, &s.block(0.86, 0.62, 0.12, 0.08, 0.03), place([0.0, -0.68, -0.28], [0.12, 0.0, 0.0]));
    b.add(STAND, Material::rubber(0x222222), &s.block(0.8, 0.05, 0.04, 0.02, 0.01), at(0.0, -0.5, 0.27));
    b.finish(0.1, -0.46, 1.0, pose)
}

fn pose(t: f32, nodes: &mut [Node]) {
    let head = place([0.0, 0.28, 0.0], [0.34 * (1.0 - settle(t - 0.15, 0.7, 7.0)), 0.0, 0.0]);
    nodes[HEAD].at = head;
    nodes[LED].at = head;
    nodes[LED].visible = t > 1.1;
    let e = ease_in_out((t - 0.55) / 0.6);
    for i in 0..BLADE_COUNT {
        let n = &mut nodes[BLADES + i];
        let turn = place([0.0, 0.0, 0.432], [0.0, 0.0, i as f32 / BLADE_COUNT as f32 * TAU]);
        let k = 1.0 - 0.55 * e;
        n.at = head * turn * at(0.15 + 0.17 * e, 0.05 + 0.04 * e, i as f32 * 0.0012) * Mat4::scaling(k, k, k);
        n.visible = e < 0.98;
    }
}
