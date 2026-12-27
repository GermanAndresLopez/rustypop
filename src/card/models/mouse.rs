//! A mouse slides to both sides, turns its wheel and lights up its base.

use super::prelude::*;
use crate::card::math::V3;

const BODY: usize = 0;
const WHEEL: usize = 1;
const GLOW: usize = 2;

/// A palm's shape: higher at the back, narrower in the middle.
fn warp([x, y, z]: V3) -> V3 {
    let k = z / 1.05;
    let high = 1.06 - 0.3 * k - 0.2 * k * k;
    [x * (1.0 - 0.1 * (k * 2.6).cos() * if y > 0.0 { 1.0 } else { 0.6 }), if y > 0.0 { y * high } else { y * 0.5 }, z]
}

/// The height of the back at a place seen from above.
fn top(x: f32, z: f32) -> f32 {
    let a = (z.abs() / 1.05).min(1.0).powf(2.0 / 0.76) + (x.abs() / 0.68).min(1.0).powf(2.0 / 0.76);
    let y = 0.68 * (1.0 - a.powf(0.76 / 0.78)).max(0.0).powf(0.39);
    warp([0.0, y, z])[1]
}

pub fn build(mut b: Builder) -> Model {
    let (f, s) = (b.finish, b.shapes);
    let (dark, black) = (Material::rubber(f.dark), Material::matte(0x08080a));
    b.add(BODY, Material::plastic(f.body), &s.pebble([1.36, 1.36, 2.1], 0.78, 0.76, 0.0, FRAC_PI_2, Some(warp)), Mat4::IDENTITY);
    b.add(BODY, dark, &s.pebble([1.34, 0.4, 2.08], 0.5, 0.76, -FRAC_PI_2, 0.0, Some(warp)), at(0.0, -0.012, 0.0));
    let line = |way: &dyn Fn(f32) -> V3| s.tube(&(0..=40).map(|i| way(i as f32 / 40.0)).collect::<Vec<_>>(), 0.0085, false);
    b.add(BODY, black, &line(&|a| [0.0, top(0.0, 0.1 + a * 0.915) - 0.001, 0.1 + a * 0.915]), Mat4::IDENTITY);
    b.add(BODY, black, &line(&|a| [(a - 0.5) * 1.2, top((a - 0.5) * 1.2, 0.08) - 0.001, 0.08]), Mat4::IDENTITY);
    let y = top(0.0, 0.62);
    b.add(BODY, Material::matte(0x060608), &s.block(0.2, 0.46, 0.1, 0.095, 0.03), place([0.0, y - 0.035, 0.62], [-FRAC_PI_2 + 0.36, 0.0, 0.0]));
    for z in [-0.13f32, 0.2] {
        let side = place([-0.6 + 0.012 * z.abs(), 0.17, z], [0.0, -FRAC_PI_2, 0.0]) * Mat4::rotation(-0.25, 0.0, 0.0);
        b.add(BODY, dark, &s.block(0.29, 0.085, 0.05, 0.04, 0.018), side);
    }
    b.add(WHEEL, dark, &s.rod(0.135, 0.115, 0.03), Mat4::rotation(0.0, 0.0, FRAC_PI_2));
    let ribs = if s.low { 8 } else { 14 };
    for i in 0..ribs {
        let a = i as f32 / ribs as f32 * TAU;
        b.add(WHEEL, Material::metal(0xd5d8e0), &s.block(0.1, 0.012, 0.012, 0.004, 0.002), place([0.0, a.sin() * 0.136, a.cos() * 0.136], [-a, 0.0, 0.0]));
    }
    let under = if b.hologram { Material::gloss(f.light) } else { Material::glow(f.light, 1.15) };
    b.add(GLOW, under, &s.stone(1.38, 0.05, 2.12, 0.5, 0.76), at(0.0, -0.03, 0.0));
    b.finish(0.5, 0.62, 1.0, pose)
}

fn pose(t: f32, nodes: &mut [Node]) {
    let k = t - 0.55;
    let x = if k > 0.0 && k < 1.3 { (k / 1.3 * TAU).sin() * 0.2 * (1.0 - k / 1.3 * 0.4) } else { 0.0 };
    nodes[BODY].at = at(x, 0.0, 0.0);
    nodes[WHEEL].at = place([x, top(0.0, 0.62) - 0.02, 0.62], [-ease_in_out((t - 0.5) / 2.0) * 12.0, 0.0, 0.0]);
    nodes[GLOW].at = nodes[BODY].at;
    nodes[GLOW].visible = t > 0.45;
}
