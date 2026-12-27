//! A pen comes down and draws a line.

use super::prelude::*;
use crate::card::math::V3;

const PEN: usize = 0;
const INK: usize = 1;

/// The line, `a` from 0 to 1.
fn line(a: f32) -> V3 {
    [-1.3 + a * 1.55, -1.02 + (a * 10.0).sin() * 0.2 * (1.0 - a * 0.5), 0.25]
}

pub fn build(mut b: Builder) -> Model {
    let (f, s) = (b.finish, b.shapes);
    let (body, down) = (Material::plastic(f.body), |y| place([0.0, y, 0.0], [0.0, 0.0, PI]));
    b.add(PEN, body, &s.rod(0.13, 2.2, 0.03), Mat4::IDENTITY);
    b.add(PEN, body, &s.lathe(&[[0.13, 0.0], [0.115, 0.16], [0.06, 0.38], [0.045, 0.42]]), down(-1.08));
    b.add(PEN, Material::rubber(f.dark), &s.soft_lathe(&[[0.05, 0.0], [0.035, 0.08], [0.012, 0.14], [0.0, 0.145]]), down(-1.48));
    b.add(PEN, Material::metal(0xd7dae2), &s.rod(0.1325, 0.05, 0.01), at(0.0, 0.82, 0.0));
    b.add(PEN, body, &s.soft_lathe(&[[0.13, 0.0], [0.128, 0.05], [0.1, 0.12], [0.05, 0.15], [0.0, 0.155]]), at(0.0, 1.08, 0.0));
    b.add(PEN, Material::satin(f.light), &s.block(0.06, 0.42, 0.03, 0.028, 0.01), at(0.0, -0.55, 0.122));
    let n = if s.low { 60 } else { 110 };
    b.add(INK, Material::glow(f.light, 1.1), &s.tube(&(0..=n).map(|i| line(i as f32 / n as f32)).collect::<Vec<_>>(), 0.026, false), Mat4::IDENTITY);
    b.finish(0.05, -0.2, 1.0, pose)
}

fn pose(t: f32, nodes: &mut [Node]) {
    let e = ease_in_out((t - 0.3) / 1.3);
    nodes[INK].drawn = e;
    let turn = Mat4::rotation(-0.42, 0.0, -0.62);
    // The tip follows the line.
    let (tip, to) = (turn.point([0.0, -1.62, 0.0]), line(e));
    nodes[PEN].at = at(to[0] - tip[0], to[1] - tip[1], to[2] - tip[2] + 0.02 + 0.12 * (1.0 - t / 0.3).max(0.0)) * turn;
}
