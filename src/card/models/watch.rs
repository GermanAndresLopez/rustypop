//! A watch swings upright and fills its rings.

use super::prelude::*;

pub fn build(mut b: Builder) -> Model {
    let (f, s) = (b.finish, b.shapes);
    let (case, strap) = (Material::satin(f.body), Material::rubber(f.dark));
    for side in [1.0, -1.0] {
        let way: Vec<[f32; 2]> = (0..=8).map(|i| i as f32 / 8.0).map(|a| [side * (0.55 + a * 1.05), -0.02 - 0.75 * a * a]).collect();
        b.add(0, strap, &s.strap(&way, 0.8, 0.12, 0.18), Mat4::IDENTITY);
    }
    for i in 0..3 {
        let i = i as f32;
        b.add(0, Material::matte(0x000000), &s.rod(0.032, 0.02, 0.004), place([0.0, -0.98 - i * 0.17, -0.06 - i * 0.12], [FRAC_PI_2 - 0.55, 0.0, 0.0]));
    }
    let facing = |z: f32| place([0.0, 0.0, z], [FRAC_PI_2, 0.0, 0.0]);
    b.add(0, case, &s.soft_lathe(&[[0.0, -0.17], [0.55, -0.17], [0.7, -0.12], [0.76, 0.0], [0.76, 0.08], [0.72, 0.15], [0.67, 0.17]]), facing(0.0));
    b.add(0, Material::metal(0xeceef3), &s.ring(0.69, 0.022, TAU), at(0.0, 0.0, 0.165));
    b.add(0, Material::glass(0x040406), &s.rod(0.68, 0.05, 0.02), facing(0.155));
    b.add(0, case, &s.rod(0.09, 0.12, 0.03), place([0.81, 0.2, 0.0], [0.0, 0.0, FRAC_PI_2]));
    b.add(0, Material::metal(f.light), &s.rod(0.092, 0.03, 0.004), place([0.86, 0.2, 0.0], [0.0, 0.0, FRAC_PI_2]));
    b.add(0, case, &s.block(0.06, 0.3, 0.1, 0.03, 0.02), place([0.75, -0.2, 0.0], [0.0, 0.0, -0.26]));
    b.add_screen(0, ScreenKind::Watch, &s.disc(0.655), at(0.0, 0.0, 0.183));
    b.finish(0.06, -0.5, 1.0, pose)
}

fn pose(t: f32, nodes: &mut [Node]) {
    nodes[0].at = Mat4::rotation(0.0, 0.0, 0.25 * (1.0 - settle(t - 0.1, 0.7, 6.0)));
}
