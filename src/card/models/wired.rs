//! Earphones on a cable: their plug goes into its socket.

use super::prelude::*;

const SOCKET: usize = 0;
const PHONES: usize = 1;
const RING: usize = 2;
const WAVE: usize = 3;

/// The second at which the plug is in.
const LANDS: f32 = 0.72;

pub fn build(mut b: Builder) -> Model {
    let (f, s) = (b.finish, b.shapes);
    let (steel, black) = (Material::metal(0xdfe2ea), Material::matte(0x000000));
    let cable = Material::rubber(f.body);
    b.add(SOCKET, Material::satin(f.body), &s.rod(0.62, 0.3, 0.07), at(0.0, -1.3, 0.0));
    b.add(SOCKET, Material::gloss(0x0d0d11), &s.rod(0.46, 0.02, 0.006), at(0.0, -1.145, 0.0));
    b.add(SOCKET, steel, &s.rod(0.13, 0.03, 0.008), at(0.0, -1.135, 0.0));
    b.add(SOCKET, black, &s.rod(0.075, 0.034, 0.004), at(0.0, -1.13, 0.0));
    b.add(RING, Material::glow(f.light, 1.3), &s.ring(0.46, 0.014, TAU), place([0.0, -1.135, 0.0], [FRAC_PI_2, 0.0, 0.0]));
    // The plug, with the rings between its contacts.
    b.add(PHONES, steel, &s.soft_lathe(&[[0.0, -1.3], [0.035, -1.29], [0.06, -1.23], [0.045, -1.18], [0.06, -1.14], [0.06, -0.86], [0.0, -0.86]]), Mat4::IDENTITY);
    for y in [-1.09, -0.98] {
        b.add(PHONES, black, &s.rod(0.062, 0.018, 0.003), at(0.0, y, 0.0));
    }
    b.add(PHONES, Material::satin(f.dark), &s.rod(0.125, 0.4, 0.03), at(0.0, -0.68, 0.0));
    b.add(PHONES, Material::satin(f.light), &s.rod(0.127, 0.03, 0.006), at(0.0, -0.56, 0.0));
    b.add(PHONES, cable, &s.tube(&[[0.0, -0.5, 0.0], [0.02, -0.3, 0.02], [0.0, -0.1, 0.0]], 0.036, true), Mat4::IDENTITY);
    b.add(PHONES, Material::satin(f.dark), &s.rod(0.07, 0.18, 0.02), at(0.0, -0.05, 0.0));
    for d in [-1.0, 1.0] {
        b.add(PHONES, cable, &s.tube(&[[0.02 * d, 0.02, 0.0], [0.16 * d, 0.2, 0.05], [0.6 * d, 0.22, 0.1], [0.8 * d, 0.42, 0.04], [0.74 * d, 0.6, 0.0]], 0.032, true), Mat4::IDENTITY);
        let ear = at(0.74 * d, 1.12, 0.0) * Mat4::rotation(0.0, -0.4 * d, 0.0);
        b.add(PHONES, Material::satin(f.body), &s.capsule(0.07, 0.4), ear * at(0.0, -0.3, -0.02));
        let ahead = ear * Mat4::rotation(FRAC_PI_2, 0.0, 0.0);
        b.add(PHONES, Material::plastic(f.body), &s.soft_lathe(&[[0.0, -0.2], [0.16, -0.19], [0.27, -0.1], [0.29, 0.02], [0.2, 0.14], [0.12, 0.18], [0.0, 0.18]]), ahead);
        b.add(PHONES, Material::rubber(f.dark), &s.soft_lathe(&[[0.0, 0.16], [0.13, 0.17], [0.215, 0.23], [0.19, 0.36], [0.1, 0.42], [0.0, 0.42]]), ahead);
        b.add(PHONES, black, &s.rod(0.07, 0.01, 0.002), ahead * at(0.0, 0.42, 0.0));
    }
    b.add_see_through(WAVE, Material::glow(f.light, 1.0), &s.ring(1.0, 0.01, TAU), Mat4::IDENTITY);
    b.finish(0.2, -0.42, 1.0, pose)
}

fn pose(t: f32, nodes: &mut [Node]) {
    let fall = unit((t - 0.5) / 0.22).powi(2);
    let since = (t - LANDS).max(0.0);
    let bounce = 0.02 * (-since * 9.0).exp() * (since * 34.0).sin();
    nodes[PHONES].at = at(0.0, 0.34 * (1.0 - fall) - 0.26 * fall + bounce, 0.0);
    nodes[RING].visible = t > LANDS;
    nodes[RING].power = 0.5 + 0.5 * unit(since * 2.0) + 0.5 * (-since * 3.0).exp();
    let p = since / 0.9;
    let k = 0.5 + 0.5 * ease_out(p);
    nodes[WAVE].visible = p > 0.0 && p < 1.0;
    nodes[WAVE].opacity = 1.0 - unit(p);
    nodes[WAVE].at = place([0.0, -1.13, 0.0], [FRAC_PI_2, 0.0, 0.0]) * Mat4::scaling(k, k, k);
}
