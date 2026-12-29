//! A monitor rises on its stand, and its picture comes on.

use super::prelude::*;

const STAND: usize = 0;
const HEAD: usize = 1;
const LED: usize = 2;

pub fn build(mut b: Builder) -> Model {
    let (f, s) = (b.finish, b.shapes);
    b.add(HEAD, Material::satin(f.body), &s.block(3.0, 1.84, 0.13, 0.1, 0.035), Mat4::IDENTITY);
    b.add(HEAD, Material::glass(0x050507), &s.block(2.94, 1.78, 0.12, 0.08, 0.008), at(0.0, 0.0, 0.012));
    b.add_screen(HEAD, ScreenKind::Tablet, &s.sheet(2.82, 1.6, 0.04), at(0.0, 0.035, 0.0745));
    b.add(HEAD, Material::satin(f.dark), &s.block(0.9, 0.7, 0.16, 0.12, 0.05), at(0.0, -0.1, -0.12));
    b.add(LED, Material::glow(f.light, 1.4), &s.block(0.12, 0.016, 0.01, 0.006, 0.002), at(0.0, -0.835, 0.074));
    b.add(STAND, Material::satin(f.body), &s.block(0.34, 1.3, 0.1, 0.05, 0.03), at(0.0, -0.75, -0.24));
    b.add(STAND, Material::satin(f.body), &s.block(1.24, 0.78, 0.07, 0.16, 0.025), place([0.0, -1.38, -0.06], [-FRAC_PI_2, 0.0, 0.0]));
    b.add(STAND, Material::rubber(f.dark), &s.block(1.12, 0.66, 0.03, 0.12, 0.006), place([0.0, -1.425, -0.06], [-FRAC_PI_2, 0.0, 0.0]));
    b.finish(0.08, -0.42, 1.0, pose)
}

fn pose(t: f32, nodes: &mut [Node]) {
    let k = settle(t - 0.1, 0.8, 8.0);
    let head = place([0.0, -0.32 * (1.0 - k), 0.0], [-0.16 * (1.0 - k), 0.0, 0.0]);
    nodes[HEAD].at = head;
    nodes[LED].at = head;
    nodes[LED].visible = t > 0.35;
}
