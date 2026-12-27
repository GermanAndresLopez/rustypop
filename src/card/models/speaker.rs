//! A speaker beats and sends out rings of sound while its top lights up.

use super::prelude::*;

const BODY: usize = 0;
const TOP: usize = 1;
const WAVES: [usize; 3] = [2, 3, 4];

pub fn build(mut b: Builder) -> Model {
    let (f, s) = (b.finish, b.shapes);
    let wall = [[0.0, -1.0], [0.6, -1.0], [0.74, -0.95], [0.82, -0.8], [0.86, -0.4], [0.87, 0.0], [0.86, 0.4], [0.82, 0.8], [0.76, 0.93], [0.7, 0.97]];
    b.add(BODY, Material::fabric(f.body, 56.0, 26.0), &s.soft_lathe(&wall), Mat4::IDENTITY);
    b.add(BODY, Material::rubber(f.dark), &s.rod(0.62, 0.08, 0.03), at(0.0, -1.01, 0.0));
    b.add(BODY, Material::metal(0xcfd2da), &s.ring(0.715, 0.03, TAU), place([0.0, 0.955, 0.0], [FRAC_PI_2, 0.0, 0.0]));
    b.add(BODY, Material::gloss(0x0b0b0e), &s.rod(0.7, 0.05, 0.02), at(0.0, 0.955, 0.0));
    b.add_screen(TOP, ScreenKind::Speaker, &s.disc(0.66), Mat4::IDENTITY);
    for w in WAVES {
        b.add_see_through(w, Material::glow(f.light, 1.0), &s.ring(1.0, 0.008, TAU), Mat4::IDENTITY);
    }
    b.finish(0.42, 0.3, 0.95, pose)
}

fn pose(t: f32, nodes: &mut [Node]) {
    let beat = unit(t - 0.5) * ((t - 0.5) * PI * 1.6).sin().abs().powi(6);
    let body = Mat4::scaling(1.0 + 0.022 * beat, 1.0 - 0.016 * beat, 1.0 + 0.022 * beat);
    nodes[BODY].at = body;
    let k = 0.7 + 0.3 * ease_out((t - 0.4) / 0.5);
    nodes[TOP].at = body * place([0.0, 0.984, 0.0], [-FRAC_PI_2, 0.0, 0.0]) * Mat4::scaling(k, k, k);
    nodes[TOP].visible = t > 0.4;
    for (i, w) in WAVES.into_iter().enumerate() {
        let since = t - 0.6 - i as f32 * 0.4;
        let p = since.max(0.0) % 1.9 / 1.6;
        let k = 0.88 + 0.75 * ease_out(p);
        nodes[w].visible = since > 0.0 && p < 1.0 && t < 5.3;
        nodes[w].opacity = 0.6 * (1.0 - unit(p)) * unit((5.3 - t) * 2.0);
        nodes[w].at = place([0.0, -0.2, 0.0], [FRAC_PI_2, 0.0, 0.0]) * Mat4::scaling(k, k, k);
    }
}
