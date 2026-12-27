//! A USB drive drops into its port, bounces, sends out two waves and blinks.

use std::f32::consts::FRAC_PI_2;

use super::super::anim::{ease_out, unit};
use super::super::math::Mat4;
use super::super::mesh::{cylinder, rounded_box, torus};
use super::{Builder, Finish, Material, Model, Node};

const PORT: usize = 0;
const DRIVE: usize = 1;
const LED: usize = 2;
const WAVES: [usize; 2] = [3, 4];

/// The second at which the drive hits the bottom of the port.
const LANDS: f32 = 0.72;

pub fn build(f: &Finish) -> Model {
    let at = Mat4::translation;
    let lying = |x, y| at(x, y, 0.0) * Mat4::rotation(-FRAC_PI_2, 0.0, 0.0);
    let (steel, black) = (Material::metal(0xdfe2ea), Material::matte(0x000000));
    let mut b = Builder::default();

    b.add(DRIVE, Material::satin(f.body), &rounded_box(0.78, 1.3, 0.3, 0.17, 0.05), at(0.0, 0.78, 0.0));
    b.add(DRIVE, Material::gloss(f.dark), &rounded_box(0.5, 0.74, 0.31, 0.1, 0.008), at(0.0, 0.84, 0.0));
    b.add(DRIVE, steel, &torus(0.085, 0.02), at(0.0, 1.28, 0.15));
    b.add(DRIVE, black, &cylinder(0.078, 0.306, 0.004), at(0.0, 1.28, 0.0) * Mat4::rotation(FRAC_PI_2, 0.0, 0.0));
    b.add(DRIVE, steel, &rounded_box(0.56, 0.56, 0.2, 0.025, 0.012), at(0.0, -0.1, 0.0));
    for x in [-0.13, 0.13] {
        b.add(DRIVE, Material::matte(0x060608), &rounded_box(0.1, 0.1, 0.02, 0.008, 0.004), at(x, -0.06, 0.094));
    }
    b.add(LED, Material::glow(f.light, 1.5), &rounded_box(0.2, 0.026, 0.012, 0.012, 0.004), at(0.0, 0.6, 0.158));

    b.add(PORT, Material::satin(0xc4c7cf), &rounded_box(2.1, 1.02, 0.34, 0.24, 0.06), lying(0.0, -0.86));
    b.add(PORT, Material::gloss(0x0d0d11), &rounded_box(1.86, 0.8, 0.01, 0.17, 0.003), lying(0.0, -0.692));
    b.add(PORT, black, &rounded_box(0.64, 0.27, 0.012, 0.03, 0.003), lying(0.0, -0.686));
    for x in [-0.72, 0.72] {
        b.add(PORT, black, &rounded_box(0.32, 0.12, 0.012, 0.055, 0.003), lying(x, -0.686));
    }
    for w in WAVES {
        b.add_see_through(w, Material::glow(f.light, 1.0), &torus(1.0, 0.01), Mat4::IDENTITY);
    }
    b.finish(0.26, -0.46, 1.0, pose)
}

fn pose(t: f32, nodes: &mut [Node]) {
    let fall = unit((t - 0.5) / 0.22).powi(2);
    let since = t - LANDS;
    let bounce = if since > 0.0 { 0.035 * (-since * 9.0).exp() * (since * 34.0).sin() } else { 0.0 };
    let drive = Mat4::translation(0.0, (1.0 - fall) * 0.62 - 0.27 * fall + bounce, 0.0);
    nodes[DRIVE].at = drive;
    nodes[LED].at = drive;
    nodes[LED].visible = t > LANDS + 0.02 && (t > 2.4 || (t * 10.0) as i32 % 3 != 0);
    for (i, w) in WAVES.into_iter().enumerate() {
        let p = (since - i as f32 * 0.14) / 0.8;
        let grown = ease_out(p);
        nodes[w].visible = p > 0.0 && p < 1.0;
        nodes[w].opacity = 1.0 - unit(p);
        nodes[w].at =
            Mat4::translation(0.0, -0.67, 0.0) * Mat4::rotation(FRAC_PI_2, 0.0, 0.0) * Mat4::scaling(0.4 + grown * 0.62, 0.2 + grown * 0.27, 1.0);
    }
}
