//! A drawing tablet: the pen comes down on it and draws a line.

use super::prelude::*;
use crate::card::math::V3;

const SLATE: usize = 0;
const PEN: usize = 1;
const INK: usize = 2;
const RING: usize = 3;

/// The line on the surface, `a` from 0 to 1.
fn line(a: f32) -> V3 {
    [-0.55 + a * 1.5, 0.085, 0.28 - (a * 9.0).sin() * 0.34 * (1.0 - a * 0.45)]
}

pub fn build(mut b: Builder) -> Model {
    let (f, s) = (b.finish, b.shapes);
    let lying = |x, y, z| place([x, y, z], [-FRAC_PI_2, 0.0, 0.0]);
    b.add(SLATE, Material::satin(f.body), &s.block(3.0, 1.9, 0.12, 0.16, 0.04), lying(0.0, 0.0, 0.0));
    b.add(SLATE, Material::matte(f.dark), &s.block(2.26, 1.62, 0.02, 0.07, 0.005), lying(0.26, 0.058, 0.0));
    for z in [-0.62, -0.38, 0.38, 0.62] {
        b.add(SLATE, Material::gloss(f.dark), &s.block(0.28, 0.16, 0.04, 0.05, 0.01), lying(-1.2, 0.062, z));
    }
    b.add(RING, Material::glow(f.light, 1.2), &s.ring(0.14, 0.016, TAU), lying(-1.2, 0.066, 0.0));
    let down = |y| place([0.0, y, 0.0], [0.0, 0.0, PI]);
    b.add(PEN, Material::plastic(f.body), &s.rod(0.085, 1.4, 0.02), Mat4::IDENTITY);
    b.add(PEN, Material::rubber(f.dark), &s.rod(0.092, 0.4, 0.02), at(0.0, -0.46, 0.0));
    b.add(PEN, Material::plastic(f.body), &s.soft_lathe(&[[0.085, 0.0], [0.075, 0.1], [0.03, 0.24], [0.012, 0.28], [0.0, 0.285]]), down(-0.69));
    b.add(PEN, Material::satin(f.light), &s.rod(0.087, 0.05, 0.01), at(0.0, 0.55, 0.0));
    let n = if s.low { 60 } else { 110 };
    b.add(INK, Material::glow(f.light, 1.2), &s.tube(&(0..=n).map(|i| line(i as f32 / n as f32)).collect::<Vec<_>>(), 0.022, false), Mat4::IDENTITY);
    b.finish(0.72, -0.34, 1.0, pose)
}

fn pose(t: f32, nodes: &mut [Node]) {
    let e = ease_in_out((t - 0.4) / 1.4);
    nodes[INK].drawn = e;
    nodes[RING].visible = t > 0.3;
    let turn = Mat4::rotation(0.3, 0.0, -0.55);
    // The tip follows the line.
    let (tip, to) = (turn.point([0.0, -0.975, 0.0]), line(e));
    nodes[PEN].at = at(to[0] - tip[0], to[1] - tip[1] + 0.4 * (1.0 - ease_out(t / 0.4)), to[2] - tip[2]) * turn;
}
