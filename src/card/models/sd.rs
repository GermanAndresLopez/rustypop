//! A memory card slides into its slot, and the slot's lamp lights up.

use super::prelude::*;
use crate::card::mesh::Outline;

const SLOT: usize = 0;
const CARD: usize = 1;
const LED: usize = 2;

/// The second at which the card is in.
const LANDS: f32 = 0.72;

pub fn build(mut b: Builder) -> Model {
    let (f, s) = (b.finish, b.shapes);
    let lying = |x, y, z| place([x, y, z], [-FRAC_PI_2, 0.0, 0.0]);
    // One corner is cut, so that it goes in only one way round.
    let (x, y, r) = (0.68, 0.9, 0.07);
    let outline = Outline::new(-x + r, -y, 6)
        .line(x - 0.3, -y)
        .line(x, -y + 0.3)
        .line(x, y - r)
        .curve([x, y - r * 0.45], [x - r * 0.45, y], [x - r, y])
        .line(-x + r, y)
        .curve([-x + r * 0.45, y], [-x, y - r * 0.45], [-x, y - r])
        .line(-x, -y + r)
        .curve([-x, -y + r * 0.45], [-x + r * 0.45, -y], [-x + r, -y]);
    b.add(CARD, Material::satin(f.body), &s.extrude(outline, 0.14, 0.02), at(0.0, 0.42, 0.0));
    b.add(CARD, Material::satin(0xf3f3f5), &s.block(1.1, 0.86, 0.012, 0.06, 0.003), at(0.0, 0.76, 0.071));
    b.add(CARD, Material::satin(f.light), &s.block(1.1, 0.3, 0.014, 0.06, 0.003), at(0.0, 1.04, 0.0715));
    for (i, w) in [0.7, 0.46].into_iter().enumerate() {
        b.add(CARD, Material::matte(f.dark), &s.block(w, 0.06, 0.006, 0.02, 0.001), at(-0.44 + w / 2.0, 0.74 - i as f32 * 0.15, 0.079));
    }
    for i in 0..7 {
        b.add(CARD, Material::metal(0xe0b45c), &s.block(0.09, 0.26, 0.012, 0.02, 0.003), at(-0.52 + i as f32 * 0.135, 0.09, 0.07));
    }
    b.add(CARD, Material::matte(f.light), &s.block(0.05, 0.18, 0.08, 0.01, 0.004), at(-0.69, 0.86, 0.0));
    b.add(SLOT, Material::satin(0xc4c7cf), &s.block(2.2, 1.06, 0.4, 0.24, 0.06), lying(0.0, -0.86, 0.0));
    b.add(SLOT, Material::gloss(0x0d0d11), &s.block(1.96, 0.84, 0.01, 0.17, 0.003), lying(0.0, -0.662, 0.0));
    b.add(SLOT, Material::matte(0x000000), &s.block(1.5, 0.24, 0.012, 0.04, 0.003), lying(0.0, -0.656, 0.0));
    b.add(LED, Material::glow(f.light, 1.5), &s.block(0.2, 0.04, 0.012, 0.016, 0.004), lying(0.0, -0.655, 0.28));
    b.finish(0.28, -0.44, 1.0, pose)
}

fn pose(t: f32, nodes: &mut [Node]) {
    let fall = unit((t - 0.45) / 0.27).powi(2);
    let since = (t - LANDS).max(0.0);
    let bounce = 0.03 * (-since * 9.0).exp() * (since * 30.0).sin();
    nodes[CARD].at = at(0.0, 0.42 * (1.0 - fall) - 0.42 * fall + bounce, 0.0);
    nodes[LED].visible = t > LANDS + 0.02 && (t > 2.2 || (t * 10.0) as i32 % 3 != 0);
}
