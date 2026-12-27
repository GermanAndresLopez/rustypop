//! A gamepad lights its bar, presses its buttons one after the other and turns its sticks.

use super::prelude::*;
use crate::card::mesh::Outline;

const BODY: usize = 0;
const BUTTONS: [usize; 4] = [1, 2, 3, 4];
const STICKS: [usize; 2] = [5, 6];
const RINGS: [usize; 2] = [7, 8];
const BAR: usize = 9;

/// The height of the front.
const Z: f32 = 0.265;
const PLACES: [[f32; 2]; 4] = [[0.0, 0.165], [0.165, 0.0], [0.0, -0.165], [-0.165, 0.0]];

pub fn build(mut b: Builder) -> Model {
    let (f, s) = (b.finish, b.shapes);
    let (dark, metal) = (Material::matte(f.dark), Material::metal(0xd3d6de));
    let body = Outline::new(-0.7, 0.66, if s.low { 3 } else { 14 })
        .curve([-0.3, 0.6], [0.3, 0.6], [0.7, 0.66])
        .curve([1.22, 0.74], [1.44, 0.36], [1.56, -0.16])
        .curve([1.72, -0.84], [1.6, -1.2], [1.3, -1.2])
        .curve([0.98, -1.2], [0.86, -0.56], [0.52, -0.5])
        .curve([0.3, -0.46], [-0.3, -0.46], [-0.52, -0.5])
        .curve([-0.86, -0.56], [-0.98, -1.2], [-1.3, -1.2])
        .curve([-1.6, -1.2], [-1.72, -0.84], [-1.56, -0.16])
        .curve([-1.44, 0.36], [-1.22, 0.74], [-0.7, 0.66]);
    b.add(BODY, Material::plastic(f.body), &s.extrude(body, 0.54, 0.26), Mat4::IDENTITY);
    b.add(BODY, Material::gloss(f.dark), &s.block(0.86, 0.42, 0.05, 0.12, 0.02), at(0.0, 0.27, Z - 0.008));
    for d in [-1.0, 1.0] {
        b.add(BODY, dark, &s.block(0.64, 0.2, 0.3, 0.09, 0.07), place([d * 0.93, 0.66, -0.02], [0.0, 0.0, -d * 0.16]));
        b.add(BODY, dark, &s.stone(0.56, 0.36, 0.44, 0.6, 0.7), place([d * 0.95, 0.68, -0.26], [0.3, 0.0, -d * 0.16]));
        b.add(BODY, dark, &s.block(0.05, 0.11, 0.03, 0.022, 0.008), at(d * 0.55, 0.36, Z + 0.002));
    }
    let up = [FRAC_PI_2, 0.0, 0.0];
    for (i, x) in [-0.5, 0.5].into_iter().enumerate() {
        let well = s.soft_lathe(&[[0.27, 0.0], [0.262, 0.035], [0.235, 0.045], [0.225, 0.02], [0.21, -0.03], [0.0, -0.05]]);
        b.add(BODY, dark, &well, place([x, -0.2, Z - 0.03], up));
        b.add(RINGS[i], Material::glow(f.light, 1.2), &s.ring(0.248, 0.011, TAU), at(x, -0.2, Z + 0.015));
        b.add(STICKS[i], Material::metal(0x888b94), &s.rod(0.075, 0.2, 0.01), place([0.0, 0.0, 0.08], up));
        let cap = s.soft_lathe(&[[0.0, 0.02], [0.1, 0.024], [0.155, 0.05], [0.178, 0.045], [0.186, 0.015], [0.178, -0.02], [0.12, -0.045], [0.0, -0.05]]);
        b.add(STICKS[i], Material::rubber(0x141418), &cap, place([0.0, 0.0, 0.19], up));
        b.add(STICKS[i], metal, &s.ring(0.186, 0.012, TAU), at(0.0, 0.0, 0.2));
    }
    b.add(BODY, dark, &s.rod(0.27, 0.02, 0.008), place([-1.0, 0.2, Z - 0.028], up));
    // A plain cross for the directions.
    let (a, q) = (0.075, 0.225);
    let cross = [[-a, q], [a, q], [a, a], [q, a], [q, -a], [a, -a], [a, -q], [-a, -q], [-a, -a], [-q, -a], [-q, a]];
    let cross = cross.into_iter().fold(Outline::new(-a, a, 1), |o, p| o.line(p[0], p[1]));
    b.add(BODY, Material::gloss(0x1a1b20), &s.extrude(cross, 0.1, 0.022), at(-1.0, 0.2, Z + 0.012));
    let button = s.soft_lathe(&[[0.0, 0.05], [0.05, 0.048], [0.074, 0.036], [0.08, 0.01], [0.08, -0.05], [0.0, -0.05]]);
    for (node, rgb) in BUTTONS.into_iter().zip([0xffcf4a, 0xff6a5e, 0x53d08a, 0x5aa8ff]) {
        b.add(node, Material::gloss(rgb), &button, Mat4::rotation(FRAC_PI_2, 0.0, 0.0));
    }
    b.add(BODY, metal, &s.rod(0.062, 0.04, 0.014), place([0.0, -0.08, Z - 0.004], up));
    b.add(BAR, Material::glow(f.light, 1.4), &s.block(0.44, 0.03, 0.02, 0.014, 0.005), Mat4::IDENTITY);
    b.finish(-0.36, -0.34, 1.0, pose)
}

fn pose(t: f32, nodes: &mut [Node]) {
    for (i, [x, y]) in PLACES.into_iter().enumerate() {
        let k = (t - 0.75 - i as f32 * 0.1) / 0.26;
        let down = if k > 0.0 && k < 1.0 { (k * PI).sin() * 0.045 } else { 0.0 };
        nodes[BUTTONS[i]].at = at(1.0 + x, 0.2 + y, Z + 0.008 - down);
    }
    let k = unit((t - 1.1) * 2.0) * unit(3.6 - t) * 0.3;
    for (i, x) in [-0.5, 0.5].into_iter().enumerate() {
        let a = t * 3.6 + i as f32;
        nodes[STICKS[i]].at = place([x, -0.2, Z - 0.03], [a.sin() * k, a.cos() * k, 0.0]);
        nodes[RINGS[i]].visible = t > 0.45 + i as f32 * 0.1;
    }
    nodes[BAR].visible = t > 0.35;
    nodes[BAR].at = at(0.0, 0.27, Z + 0.024) * Mat4::scaling(0.05 + 0.95 * ease_out((t - 0.35) / 0.6), 1.0, 1.0);
}
