//! A steering wheel swings to both sides and comes to rest.

use super::prelude::*;

const BASE: usize = 0;
const WHEEL: usize = 1;
const LAMPS: usize = 2;

pub fn build(mut b: Builder) -> Model {
    let (f, s) = (b.finish, b.shapes);
    let facing = |x, y, z| place([x, y, z], [FRAC_PI_2, 0.0, 0.0]);
    b.add(WHEEL, Material::rubber(f.dark), &s.ring(1.12, 0.125, TAU), Mat4::IDENTITY);
    // The mark at the top.
    let turned = |a: f32| place([0.0; 3], [0.0, 0.0, a]);
    b.add(WHEEL, Material::satin(f.light), &s.ring(1.12, 0.131, 0.16), turned(FRAC_PI_2 - 0.08));
    let metal = Material::metal(0xc9ccd4);
    for (a, w) in [(0.0, 0.3), (PI, 0.3), (-FRAC_PI_2, 0.36)] {
        b.add(WHEEL, metal, &s.block(0.86, w, 0.07, 0.05, 0.02), turned(a) * at(0.66, 0.0, -0.01));
        b.add(WHEEL, Material::matte(f.dark), &s.block(0.34, w * 0.4, 0.075, 0.05, 0.01), turned(a) * at(0.7, 0.0, -0.01));
    }
    b.add(WHEEL, Material::satin(f.body), &s.rod(0.4, 0.2, 0.05), facing(0.0, 0.0, 0.04));
    b.add(WHEEL, Material::gloss(f.dark), &s.rod(0.27, 0.03, 0.01), facing(0.0, 0.0, 0.15));
    for (x, y) in [(-0.5, 0.06), (0.5, 0.06), (-0.5, -0.07), (0.5, -0.07)] {
        b.add(WHEEL, Material::gloss(if y > 0.0 { f.light } else { f.body }), &s.rod(0.045, 0.05, 0.012), facing(x, y, 0.035));
    }
    b.add(BASE, Material::satin(f.dark), &s.rod(0.2, 0.5, 0.03), facing(0.0, 0.0, -0.28));
    b.add(BASE, Material::satin(f.body), &s.block(1.24, 1.0, 0.8, 0.24, 0.09), at(0.0, -0.2, -0.86));
    b.add(BASE, Material::rubber(f.dark), &s.block(1.5, 0.9, 0.22, 0.14, 0.04), place([0.0, -0.82, -0.84], [-FRAC_PI_2, 0.0, 0.0]));
    for i in 0..5 {
        b.add(LAMPS, Material::glow(f.light, 1.4), &s.block(0.1, 0.035, 0.012, 0.014, 0.004), at(-0.28 + i as f32 * 0.14, 0.2, -0.455));
    }
    b.finish(0.14, -0.55, 1.0, pose)
}

fn pose(t: f32, nodes: &mut [Node]) {
    let since = (t - 0.35).max(0.0);
    let swing = 1.15 * (-since * 1.5).exp() * (since * 4.6).sin();
    nodes[WHEEL].at = place([0.0; 3], [0.0, 0.0, swing]);
    nodes[LAMPS].visible = t > 0.35;
}
