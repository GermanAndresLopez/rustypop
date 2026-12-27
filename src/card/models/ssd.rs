//! A disk's cable plugs in and its light starts to work.

use super::prelude::*;

const DISK: usize = 0;
const LED: usize = 1;
const CABLE: usize = 2;

pub fn build(mut b: Builder) -> Model {
    let (f, s) = (b.finish, b.shapes);
    let lying = |x, y, z| place([x, y, z], [-FRAC_PI_2, 0.0, 0.0]);
    b.add(DISK, Material::satin(f.body), &s.block(1.7, 1.16, 0.26, 0.2, 0.06), lying(0.0, 0.0, 0.0));
    for i in 0..9 {
        b.add(DISK, Material::matte(f.dark), &s.block(0.028, 0.72, if s.low { 0.08 } else { 0.02 }, 0.012, 0.004), lying(-0.1 + i as f32 * 0.082, 0.13, 0.0));
    }
    b.add(DISK, Material::metal(0xe6e8ee), &s.rod(0.05, 0.012, 0.003), at(-0.62, 0.13, 0.36));
    b.add(DISK, Material::matte(0x000000), &s.block(0.26, 0.09, 0.02, 0.04, 0.005), place([0.846, 0.0, 0.0], [0.0, FRAC_PI_2, 0.0]));
    b.add(LED, Material::glow(f.light, 1.5), &s.block(0.12, 0.028, 0.012, 0.013, 0.003), lying(-0.58, 0.132, -0.38));
    b.add(CABLE, Material::satin(0xcfd2da), &s.block(0.32, 0.23, 0.15, 0.07, 0.03), at(1.12, 0.0, 0.0));
    b.add(CABLE, Material::metal(0xe9ebf0), &s.block(0.12, 0.16, 0.055, 0.026, 0.01), place([0.92, 0.0, 0.0], [FRAC_PI_2, 0.0, 0.0]));
    b.add(CABLE, Material::rubber(f.dark), &s.rod(0.05, 0.12, 0.02), place([1.32, 0.0, 0.0], [0.0, 0.0, FRAC_PI_2]));
    let way = [[1.34, 0.0, 0.0], [1.6, 0.0, 0.02], [1.78, -0.02, 0.28], [1.6, -0.06, 0.72], [1.0, -0.09, 0.86], [0.2, -0.09, 0.84], [-0.7, -0.09, 0.9], [-1.25, -0.09, 0.72]];
    b.add(CABLE, Material::fabric(f.dark, 90.0, 3.0), &s.tube(&way, 0.036, true), Mat4::IDENTITY);
    b.finish(0.7, -0.42, 1.0, pose)
}

fn pose(t: f32, nodes: &mut [Node]) {
    nodes[CABLE].at = at(0.5 * (1.0 - settle(t - 0.45, 0.9, 9.0)), 0.0, 0.0);
    let push = if t > 0.6 { -0.03 * (-(t - 0.6) * 10.0).exp() * ((t - 0.6) * 30.0).sin() } else { 0.0 };
    nodes[DISK].at = at(push, 0.0, 0.0);
    nodes[LED].at = nodes[DISK].at;
    nodes[LED].visible = t > 0.75 && (t > 4.0 || (t * 23.0).sin() * (t * 9.0).sin() > -0.3);
}
