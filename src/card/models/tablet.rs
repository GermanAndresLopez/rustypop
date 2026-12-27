//! A tablet wakes up and its pen snaps onto its edge.

use super::prelude::*;

const BODY: usize = 0;
const PEN: usize = 1;

pub fn build(mut b: Builder) -> Model {
    let (f, s) = (b.finish, b.shapes);
    b.add(BODY, Material::satin(f.body), &s.block(2.7, 1.96, 0.11, 0.17, 0.035), Mat4::IDENTITY);
    b.add(BODY, Material::glass(0x050507), &s.block(2.64, 1.9, 0.115, 0.15, 0.008), at(0.0, 0.0, 0.004));
    b.add_screen(BODY, ScreenKind::Tablet, &s.sheet(2.5, 1.76, 0.09), at(0.0, 0.0, 0.0635));
    let white = Material::plastic(0xf4f4f6);
    let along = |x| place([x, 0.0, 0.0], [0.0, 0.0, FRAC_PI_2]);
    b.add(PEN, white, &s.rod(0.062, 1.7, 0.02), along(0.0));
    b.add(PEN, white, &s.soft_lathe(&[[0.062, 0.0], [0.05, 0.1], [0.012, 0.24], [0.0, 0.25]]), along(-0.85));
    b.add(PEN, Material::metal(0xc9ccd4), &s.rod(0.0635, 0.04, 0.006), along(0.7));
    b.finish(-0.12, -0.42, 1.0, pose)
}

fn pose(t: f32, nodes: &mut [Node]) {
    let k = settle(t - 0.55, 0.85, 8.0);
    nodes[PEN].at = place([0.1, 1.06 + 0.55 * (1.0 - k), 0.5 * (1.0 - k)], [0.0, 0.0, 0.35 * (1.0 - k)]);
    nodes[PEN].visible = t > 0.3;
}
