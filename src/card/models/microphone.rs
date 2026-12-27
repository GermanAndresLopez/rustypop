//! A desk microphone tips up, lights its ring and shows a level.

use super::prelude::*;

const STAND: usize = 0;
const HEAD: usize = 1;
const LED: usize = 2;
const LEVELS: [usize; 5] = [3, 4, 5, 6, 7];

pub fn build(mut b: Builder) -> Model {
    let (f, s) = (b.finish, b.shapes);
    let (metal, dark) = (Material::metal(0xd4d7de), Material::matte(f.dark));
    let mesh = Material { roughness: 0.36, pattern: Pattern::Grille(44.0, 16.0), ..Material::metal(0xaeb2bd) };
    b.add(HEAD, mesh, &s.soft_lathe(&[[0.47, 0.02], [0.475, 0.3], [0.45, 0.52], [0.36, 0.7], [0.2, 0.8], [0.0, 0.83]]), Mat4::IDENTITY);
    b.add(HEAD, metal, &s.ring(0.475, 0.03, TAU), place([0.0, 0.01, 0.0], [FRAC_PI_2, 0.0, 0.0]));
    b.add(HEAD, Material::satin(f.body), &s.soft_lathe(&[[0.465, 0.0], [0.465, -0.75], [0.44, -0.88], [0.34, -0.95], [0.0, -0.96]]), Mat4::IDENTITY);
    b.add(HEAD, metal, &s.rod(0.13, 0.05, 0.015), place([0.0, -0.36, 0.465], [FRAC_PI_2, 0.0, 0.0]));
    b.add(HEAD, dark, &s.rod(0.09, 0.06, 0.02), place([0.0, -0.36, 0.472], [FRAC_PI_2, 0.0, 0.0]));
    b.add(LED, Material::glow(f.light, 1.3), &s.ring(0.158, 0.013, TAU), at(0.0, -0.36, 0.478));
    for l in LEVELS {
        b.add(l, Material::glow(f.light, 1.2), &s.block(0.05, 0.05, 0.02, 0.02, 0.006), Mat4::IDENTITY);
    }
    b.add(STAND, metal, &s.ring(0.6, 0.035, PI), place([0.0, 0.1, 0.0], [0.0, 0.0, PI]));
    for x in [-0.555, 0.555] {
        b.add(STAND, dark, &s.rod(0.085, 0.1, 0.02), place([x, 0.1, 0.0], [0.0, 0.0, FRAC_PI_2]));
    }
    b.add(STAND, metal, &s.rod(0.045, 0.34, 0.01), at(0.0, -0.65, 0.0));
    b.add(STAND, dark, &s.soft_lathe(&[[0.0, 0.06], [0.2, 0.055], [0.5, 0.02], [0.62, -0.03], [0.62, -0.07], [0.0, -0.07]]), at(0.0, -0.86, 0.0));
    b.finish(0.1, -0.42, 1.0, pose)
}

fn pose(t: f32, nodes: &mut [Node]) {
    let head = place([0.0, 0.35, 0.0], [0.5 * (1.0 - settle(t - 0.2, 0.6, 8.0)), 0.0, 0.0]);
    nodes[HEAD].at = head;
    nodes[LED].at = head;
    nodes[LED].visible = t > 0.7;
    for (i, l) in LEVELS.into_iter().enumerate() {
        let side = i as f32 - 2.0;
        let a = unit((t - 0.9 - side.abs() * 0.07) / 0.25);
        let high = 0.6 + a * (1.6 + 1.5 * (t * 9.0 + i as f32 * 1.9).sin() * (t * 2.3 + i as f32).sin());
        nodes[l].visible = t > 0.9;
        nodes[l].at = head * at(side * 0.085, -0.13, 0.464) * Mat4::scaling(1.0, high, 1.0);
    }
}
