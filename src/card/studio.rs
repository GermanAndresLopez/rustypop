//! The light of a photo studio: large softboxes that give the long reflections of product pictures. It is worked out once, as a cube
//! whose smaller levels are the same light seen in rougher surfaces, and as the coefficients of its diffuse part.

use std::f32::consts::{PI, TAU};

use super::math::{V3, cross, dot, normalize, scale};

/// The side of the sharpest level in pixels, and how many levels there are (the roughness goes from 0 to 1 over them).
pub const SIZE: usize = 128;
pub const LEVELS: usize = 6;

const BACKGROUND: V3 = [0.17, 0.17, 0.18];

struct Panel {
    at: V3,
    half: [f32; 2],
    light: V3,
}

const fn panel(at: V3, w: f32, h: f32, power: f32, tint: V3) -> Panel {
    Panel { at, half: [w / 2.0, h / 2.0], light: [tint[0] * power, tint[1] * power, tint[2] * power] }
}

const WHITE: V3 = [1.0, 1.0, 1.0];
const PANELS: [Panel; 7] = [
    panel([0.0, 7.0, 1.5], 8.0, 5.0, 5.2, WHITE),
    panel([-7.0, 2.0, 2.0], 2.6, 8.0, 4.6, [1.0, 0.922, 0.823]),
    panel([7.0, 2.5, 0.0], 1.8, 8.0, 5.0, [0.823, 0.888, 1.0]),
    panel([0.0, 2.4, 9.0], 9.0, 1.2, 1.5, WHITE),
    panel([3.0, -1.0, 8.0], 1.0, 5.0, 0.7, WHITE),
    panel([0.0, -6.0, 0.0], 12.0, 12.0, 0.45, WHITE),
    panel([0.0, 3.0, -8.0], 10.0, 3.0, 2.2, WHITE),
];

/// The light that comes from direction `d`.
fn light(d: V3) -> V3 {
    let mut nearest = f32::MAX;
    let mut out = BACKGROUND;
    for p in &PANELS {
        let towards = normalize(p.at);
        let facing = dot(d, towards);
        if facing <= 1e-4 {
            continue;
        }
        let far = dot(p.at, towards) / facing;
        if far >= nearest {
            continue;
        }
        let back = scale(towards, -1.0);
        let side = if towards[1].abs() > 0.999 { [1.0, 0.0, 0.0] } else { normalize(cross([0.0, 1.0, 0.0], back)) };
        let up = cross(back, side);
        let hit = scale(d, far);
        let (x, y) = (dot(hit, side) - dot(p.at, side), dot(hit, up) - dot(p.at, up));
        if x.abs() < p.half[0] && y.abs() < p.half[1] {
            (nearest, out) = (far, p.light);
        }
    }
    out
}

/// Direct3D's layout of a cube: the direction of a place on a face, `u` and `v` from -1 to 1 with `v` downwards.
fn direction(face: usize, u: f32, v: f32) -> V3 {
    normalize(match face {
        0 => [1.0, -v, -u],
        1 => [-1.0, -v, u],
        2 => [u, 1.0, v],
        3 => [u, -1.0, -v],
        4 => [u, -v, 1.0],
        _ => [-u, -v, -1.0],
    })
}

fn place(d: V3) -> (usize, f32, f32) {
    let [x, y, z] = d;
    let (ax, ay, az) = (x.abs(), y.abs(), z.abs());
    if ax >= ay && ax >= az {
        if x > 0.0 { (0, -z / ax, -y / ax) } else { (1, z / ax, -y / ax) }
    } else if ay >= az {
        if y > 0.0 { (2, x / ay, z / ay) } else { (3, x / ay, -z / ay) }
    } else if z > 0.0 {
        (4, x / az, -y / az)
    } else {
        (5, -x / az, -y / az)
    }
}

pub struct Studio {
    /// For each level its six faces one after the other.
    pub levels: Vec<Vec<V3>>,
    /// The diffuse light, already divided by pi.
    pub diffuse: [V3; 9],
}

pub fn build() -> Studio {
    let texel = |i: usize, size: usize, sub: f32| (i as f32 + sub) / size as f32 * 2.0 - 1.0;
    let mut sharp = Vec::with_capacity(6 * SIZE * SIZE);
    for face in 0..6 {
        for y in 0..SIZE {
            for x in 0..SIZE {
                let mut sum = [0.0; 3];
                for (sx, sy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                    let l = light(direction(face, texel(x, SIZE, sx), texel(y, SIZE, sy)));
                    for c in 0..3 {
                        sum[c] += l[c] / 4.0;
                    }
                }
                sharp.push(sum);
            }
        }
    }
    let seen = |d: V3| -> V3 {
        let (face, u, v) = place(d);
        let at = |c: f32| (((c + 1.0) / 2.0 * SIZE as f32) as usize).min(SIZE - 1);
        sharp[(face * SIZE + at(v)) * SIZE + at(u)]
    };

    let mut diffuse = [[0.0; 3]; 9];
    for face in 0..6 {
        for y in 0..SIZE {
            for x in 0..SIZE {
                let (u, v) = (texel(x, SIZE, 0.5), texel(y, SIZE, 0.5));
                let solid = 4.0 / (SIZE * SIZE) as f32 / (1.0 + u * u + v * v).powf(1.5);
                let [dx, dy, dz] = direction(face, u, v);
                let l = sharp[(face * SIZE + y) * SIZE + x];
                let (one, two) = (0.488603 * 2.0 / 3.0, 1.092548 / 4.0);
                let basis = [
                    0.282095,
                    one * dy,
                    one * dz,
                    one * dx,
                    two * dx * dy,
                    two * dy * dz,
                    0.315392 / 4.0 * (3.0 * dz * dz - 1.0),
                    two * dx * dz,
                    0.546274 / 4.0 * (dx * dx - dy * dy),
                ];
                for (to, b) in diffuse.iter_mut().zip(basis) {
                    for c in 0..3 {
                        to[c] += l[c] * b * solid;
                    }
                }
            }
        }
    }

    // The directions a rough surface reflects to, around straight ahead, with their weights (GGX).
    const SAMPLES: u32 = 128;
    let mut levels = Vec::with_capacity(LEVELS);
    for level in 1..LEVELS {
        let (size, a) = (SIZE >> level, (level as f32 / (LEVELS - 1) as f32).powi(2));
        let lobe: Vec<(V3, f32)> = (0..SAMPLES)
            .filter_map(|i| {
                let (e1, e2) = (i as f32 / SAMPLES as f32, i.reverse_bits() as f32 / 2f32.powi(32));
                let cos = ((1.0 - e2) / (1.0 + (a * a - 1.0) * e2)).sqrt();
                let (sin, (sp, cp)) = ((1.0 - cos * cos).max(0.0).sqrt(), (TAU * e1).sin_cos());
                // The half vector (sin, cos) mirrors the view direction (0, 0, 1).
                let l = [2.0 * cos * sin * cp, 2.0 * cos * sin * sp, 2.0 * cos * cos - 1.0];
                (l[2] > 0.0).then_some((l, l[2]))
            })
            .collect();
        let total: f32 = lobe.iter().map(|l| l.1).sum();
        let mut out = Vec::with_capacity(6 * size * size);
        for face in 0..6 {
            for y in 0..size {
                for x in 0..size {
                    let n = direction(face, texel(x, size, 0.5), texel(y, size, 0.5));
                    let side = normalize(cross(if n[1].abs() < 0.99 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] }, n));
                    let up = cross(n, side);
                    let mut sum = [0.0; 3];
                    for (l, weight) in &lobe {
                        let s = seen([0, 1, 2].map(|c| side[c] * l[0] + up[c] * l[1] + n[c] * l[2]));
                        for c in 0..3 {
                            sum[c] += s[c] * weight / total;
                        }
                    }
                    out.push(sum);
                }
            }
        }
        levels.push(out);
    }
    levels.insert(0, sharp);
    debug_assert!(PI > 3.0 && levels.len() == LEVELS);
    Studio { levels, diffuse }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_direction_finds_its_own_place_on_the_cube() {
        for face in 0..6 {
            for (u, v) in [(0.0, 0.0), (0.5, -0.7), (-0.9, 0.2)] {
                let (f, a, b) = place(direction(face, u, v));
                assert!(f == face && (a - u).abs() < 1e-5 && (b - v).abs() < 1e-5, "{face} {u} {v}");
            }
        }
    }

    #[test]
    fn the_light_comes_from_above_and_rough_levels_are_softer() {
        let s = build();
        assert_eq!(s.levels.len(), LEVELS);
        assert!(light([0.0, 1.0, 0.0])[0] > 5.0 && light(normalize([0.0, -0.3, -1.0]))[0] < 0.2);
        assert!(s.diffuse[1][0] > 0.0, "more light from above than from below");
        let spread = |l: &[V3]| l.iter().map(|c| c[0]).fold(0.0, f32::max) - l.iter().map(|c| c[0]).fold(f32::MAX, f32::min);
        assert!(s.levels.windows(2).all(|w| spread(&w[1]) < spread(&w[0]) + 0.01));
    }
}
