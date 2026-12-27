//! A case opens, the two earbuds rise out of it and float; its light blinks and stays on.

use super::prelude::*;

const CASE: usize = 0;
const LED: usize = 1;
const LID: usize = 2;
const BUDS: [usize; 2] = [3, 4];

/// The angle at which the pebble is cut into case and lid.
const CUT: f32 = 0.2;

/// How high the cut lies above the pebble's middle.
fn cut_height() -> f32 {
    0.86 * CUT.sin().powf(0.62)
}

pub fn build(mut b: Builder) -> Model {
    let (f, s) = (b.finish, b.shapes);
    let (shell, dark, metal) = (Material::gloss(f.body), Material::rubber(f.dark), Material::metal(0xd9dbe2));
    let size = [2.3, 1.72, 1.12];
    let y = cut_height() - 0.28;

    b.add(CASE, shell, &s.pebble(size, 0.62, 0.72, -FRAC_PI_2, CUT, None), at(0.0, -0.28, 0.0));
    b.add(CASE, dark, &s.stone(2.1, 0.1, 0.96, 0.3, 0.72), at(0.0, y - 0.03, 0.0));
    for x in [-0.47, 0.47] {
        b.add(CASE, metal, &s.ring(0.27, 0.022, TAU), place([x, y + 0.028, 0.02], [FRAC_PI_2, 0.0, 0.0]));
    }
    b.add(CASE, metal, &s.block(0.62, 0.07, 0.09, 0.03, 0.02), at(0.0, y, -0.52));
    b.add(LED, Material::glow(0x5dff9b, 1.4), &s.rod(0.035, 0.02, 0.005), place([0.0, -0.42, 0.553], [FRAC_PI_2, 0.0, 0.0]));
    b.add(LID, shell, &s.pebble(size, 0.62, 0.72, CUT, FRAC_PI_2, None), at(0.0, -cut_height(), 0.44));
    b.add(LID, dark, &s.stone(2.06, 0.05, 0.94, 0.3, 0.72), at(0.0, 0.008, 0.44));

    for (node, d) in BUDS.into_iter().zip([-1.0, 1.0]) {
        b.add(node, shell, &s.stone(0.56, 0.52, 0.48, 0.85, 0.9), at(0.0, 0.4, 0.0));
        let tip = s.soft_lathe(&[[0.0, 0.2], [0.1, 0.19], [0.17, 0.1], [0.19, 0.0], [0.15, -0.05], [0.1, -0.07], [0.1, -0.14]]);
        b.add(node, Material::rubber(0xf4f2f0), &tip, place([-d * 0.27, 0.36, 0.14], [0.25, 0.0, d * 1.25]));
        b.add(node, shell, &s.capsule(0.105, 0.44), place([d * 0.09, 0.04, 0.02], [0.0, 0.0, d * 0.06]));
        b.add(node, metal, &s.rod(0.108, 0.05, 0.012), place([d * 0.108, -0.235, 0.02], [0.0, 0.0, d * 0.06]));
        b.add(node, dark, &s.block(0.1, 0.035, 0.03, 0.016, 0.008), place([d * 0.02, 0.56, 0.2], [-0.7, 0.0, 0.0]));
        b.add(node, Material::satin(f.light), &s.rod(0.085, 0.05, 0.012), place([d * 0.1, 0.4, 0.232], [FRAC_PI_2, 0.0, 0.0]));
    }
    b.finish(0.2, -0.42, 1.0, pose)
}

fn pose(t: f32, nodes: &mut [Node]) {
    let y = cut_height() - 0.28;
    nodes[LID].at = place([0.0, y + 0.012, -0.44], [-1.72 * settle(t - 0.35, 0.72, 7.0), 0.0, 0.0]);
    nodes[LED].visible = t > 1.6 || t > 0.3 && (t * 7.0) as i32 % 2 == 0;
    for (i, d) in [-1.0f32, 1.0].into_iter().enumerate() {
        let k = settle(t - 0.72 - i as f32 * 0.09, 0.75, 7.0);
        let n = &mut nodes[BUDS[i]];
        n.visible = t > 0.5;
        let float = (t * 1.5 + i as f32 * 1.4).sin() * 0.025 * unit(t - 2.0);
        n.at = place([d * (0.47 + 0.05 * k), y - 0.55 + k * 0.83 + float, 0.04 + 0.04 * k], [0.0, d * (1.0 - k) * 1.7 - d * 0.25 * k, 0.0]);
    }
}
