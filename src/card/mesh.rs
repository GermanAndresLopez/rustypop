//! Shapes made by code: a rounded plate with a bevel, bodies of revolution and rings.

use std::f32::consts::{PI, TAU};

use super::math::{Mat4, V3, normalize};

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Vertex {
    pub position: V3,
    pub normal: V3,
}

/// Triangles that turn counter-clockwise seen from outside.
#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

impl Mesh {
    pub fn append(&mut self, other: &Mesh, at: &Mat4) {
        let (first, normals) = (self.vertices.len() as u32, at.for_normals());
        self.vertices.extend(other.vertices.iter().map(|v| Vertex { position: at.point(v.position), normal: normalize(normals.point(v.normal)) }));
        self.indices.extend(other.indices.iter().map(|i| i + first));
    }

    fn vertex(&mut self, position: V3, normal: V3) -> u32 {
        self.vertices.push(Vertex { position, normal });
        self.vertices.len() as u32 - 1
    }

    /// Joins rows of `width` vertices that begin at `first`. `closed`: the last column joins the first.
    fn grid(&mut self, first: u32, rows: u32, width: u32, closed: bool) {
        for r in 0..rows - 1 {
            for c in 0..if closed { width } else { width - 1 } {
                let next = (c + 1) % width;
                let (a, b) = (first + r * width + c, first + r * width + next);
                self.indices.extend([a, a + width, b, b, a + width, b + width]);
            }
        }
    }
}

/// The outline of a rounded rectangle with soft, continuous corners, counter-clockwise.
fn plate(w: f32, h: f32, r: f32) -> Vec<[f32; 2]> {
    const STEPS: usize = 10;
    let q = (r * 1.32).min(w / 2.0).min(h / 2.0);
    let (x, y, k) = (w / 2.0, h / 2.0, 0.33 * q);
    // Each corner is one cubic curve: start, the two handles, end.
    let corners = [
        [[x, y - q], [x, y - k], [x - k, y], [x - q, y]],
        [[-x + q, y], [-x + k, y], [-x, y - k], [-x, y - q]],
        [[-x, -y + q], [-x, -y + k], [-x + k, -y], [-x + q, -y]],
        [[x - q, -y], [x - k, -y], [x, -y + k], [x, -y + q]],
    ];
    let mut out: Vec<[f32; 2]> = Vec::with_capacity(corners.len() * (STEPS + 1));
    for c in corners {
        for i in 0..=STEPS {
            let (t, u) = (i as f32 / STEPS as f32, 1.0 - i as f32 / STEPS as f32);
            let f = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            let p = [0, 1].map(|a| (0..4).map(|j| f[j] * c[j][a]).sum::<f32>());
            // Corners that meet share a point.
            if out.last().is_none_or(|l| (l[0] - p[0]).hypot(l[1] - p[1]) > 1e-5) {
                out.push(p);
            }
        }
    }
    if out.len() > 1 && (out[0][0] - out[out.len() - 1][0]).hypot(out[0][1] - out[out.len() - 1][1]) < 1e-5 {
        out.pop();
    }
    out
}

/// Gives a convex outline the depth `d`, with edges rounded by `b`.
fn extrude(outline: &[[f32; 2]], d: f32, b: f32) -> Mesh {
    let n = outline.len();
    let b = b.min(d * 0.49);
    // At each point the way outwards, longer where the outline turns so that all sides move by the same amount.
    let out: Vec<([f32; 2], f32)> = (0..n)
        .map(|i| {
            let side = |a: [f32; 2], c: [f32; 2]| {
                let (x, y) = (c[0] - a[0], c[1] - a[1]);
                let len = x.hypot(y).max(1e-9);
                [y / len, -x / len]
            };
            let (p, q) = (side(outline[(i + n - 1) % n], outline[i]), side(outline[i], outline[(i + 1) % n]));
            let m = normalize([p[0] + q[0], p[1] + q[1], 0.0]);
            ([m[0], m[1]], 1.0 / (m[0] * p[0] + m[1] * p[1]).max(0.5))
        })
        .collect();
    let steps = if b < 0.012 { 2 } else if b < 0.035 { 4 } else { 8 };
    let mut mesh = Mesh::default();
    // The flat sides are lit as if they were very slightly domed, the more the thinner their edge: they catch the studio's panels
    // as a polished product does, where a truly flat one reflects a single dull tone.
    let dome = if b < 0.012 { 0.39f32 } else if b < 0.035 { 0.2 } else if b < 0.08 { 0.13 } else { 0.07 }.sin();
    let half = [0, 1].map(|a| outline.iter().map(|p| p[a].abs()).fold(1e-6, f32::max));
    let ring = |mesh: &mut Mesh, angle: f32, flat: bool| {
        let (s, c) = angle.sin_cos();
        let (inset, z) = (b * (1.0 - s), c * b + c.signum() * (d / 2.0 - b));
        let first = mesh.vertices.len() as u32;
        for (p, (m, long)) in outline.iter().zip(&out) {
            let normal = if flat { normalize([p[0] / half[0] * dome, p[1] / half[1] * dome, c.signum()]) } else { [m[0] * s, m[1] * s, c] };
            mesh.vertex([p[0] - m[0] * long * inset, p[1] - m[1] * long * inset, z], normal);
        }
        first
    };
    let first = ring(&mut mesh, 0.0, false);
    for side in 0..2 {
        for i in 0..=steps {
            if side + i > 0 {
                // The two rings at the widest place lie at different depths: a hair to either side of it.
                let nudge = if side == 0 && i == steps { -1e-4 } else if side == 1 && i == 0 { 1e-4 } else { 0.0 };
                ring(&mut mesh, (side as f32 + i as f32 / steps as f32) * PI / 2.0 + nudge, false);
            }
        }
    }
    mesh.grid(first, 2 * (steps + 1), n as u32, true);
    for (angle, front) in [(0.0, true), (PI, false)] {
        let at = ring(&mut mesh, angle, true);
        let z = if front { d / 2.0 } else { -d / 2.0 };
        let centre = mesh.vertex([0.0, 0.0, z], [0.0, 0.0, z.signum()]);
        for i in 0..n as u32 {
            let (a, c) = (at + i, at + (i + 1) % n as u32);
            mesh.indices.extend(if front { [centre, a, c] } else { [centre, c, a] });
        }
    }
    mesh
}

/// A box with rounded corners in the xy plane (radius `r`) and rounded edges (`b`).
pub fn rounded_box(w: f32, h: f32, d: f32, r: f32, b: f32) -> Mesh {
    extrude(&plate(w, h, r), d, b)
}

/// Turns a profile of (radius, height) points, from the bottom to the top, about the y axis. Bends sharper than about 40 degrees
/// stay sharp.
pub fn lathe(profile: &[[f32; 2]], sides: u32) -> Mesh {
    let normals: Vec<[f32; 2]> = profile
        .windows(2)
        .map(|p| {
            let (x, y) = (p[1][0] - p[0][0], p[1][1] - p[0][1]);
            let len = x.hypot(y).max(1e-9);
            [y / len, -x / len]
        })
        .collect();
    let mut mesh = Mesh::default();
    for (i, n) in normals.iter().enumerate() {
        let blend = |other: Option<&[f32; 2]>| match other {
            Some(o) if n[0] * o[0] + n[1] * o[1] > 0.76 => {
                let len = (n[0] + o[0]).hypot(n[1] + o[1]);
                [(n[0] + o[0]) / len, (n[1] + o[1]) / len]
            }
            _ => *n,
        };
        let first = mesh.vertices.len() as u32;
        // From the top down, so that the rows turn the way `grid` wants them.
        for (p, m) in [(profile[i + 1], blend(normals.get(i + 1))), (profile[i], blend(i.checked_sub(1).and_then(|j| normals.get(j))))] {
            for s in 0..sides {
                let (sin, cos) = (s as f32 / sides as f32 * TAU).sin_cos();
                mesh.vertex([p[0] * cos, p[1], -p[0] * sin], [m[0] * cos, m[1], -m[0] * sin]);
            }
        }
        mesh.grid(first, 2, sides, true);
    }
    mesh
}

/// A disc or rod about the y axis, its edges broken by `b`.
pub fn cylinder(r: f32, h: f32, b: f32) -> Mesh {
    let (y, k) = (h / 2.0, b * 0.3);
    let sides = ((r * 160.0) as u32).clamp(16, 72);
    lathe(&[[0.0, -y], [r - b, -y], [r - k, -y + k], [r, -y + b], [r, y - b], [r - k, y - k], [r - b, y], [0.0, y]], sides)
}

/// A ring in the xy plane.
pub fn torus(radius: f32, tube: f32) -> Mesh {
    let (around, across) = (((radius * 110.0) as u32).clamp(28, 96), ((tube * 300.0) as u32).clamp(8, 20));
    let mut mesh = Mesh::default();
    for j in 0..=across {
        let (sv, cv) = (j as f32 / across as f32 * TAU).sin_cos();
        for i in 0..around {
            let (su, cu) = (i as f32 / around as f32 * TAU).sin_cos();
            let r = radius + tube * cv;
            mesh.vertex([r * cu, r * su, tube * sv], [cv * cu, cv * su, sv]);
        }
    }
    // The rows climb here: turned the other way round.
    mesh.grid(0, across + 1, around, true);
    for t in mesh.indices.as_chunks_mut::<3>().0 {
        t.swap(1, 2);
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::math::{cross, dot, sub};

    fn check(name: &str, m: &Mesh, size: V3) {
        let at = |i: u32| m.vertices[i as usize];
        for t in m.indices.as_chunks::<3>().0 {
            let (a, b, c) = (at(t[0]), at(t[1]), at(t[2]));
            let face = cross(sub(b.position, a.position), sub(c.position, a.position));
            if dot(face, face).sqrt() < 1e-7 {
                continue; // at the axis two corners fall together
            }
            for v in [a, b, c] {
                assert!((dot(v.normal, v.normal) - 1.0).abs() < 1e-3, "{name}: a normal is not of length one");
                assert!(dot(normalize(face), v.normal) > 0.0, "{name}: a triangle faces inwards at {:?}", v.position);
            }
        }
        for (axis, want) in size.iter().enumerate() {
            let of = |f: fn(f32, f32) -> f32, start| m.vertices.iter().map(|v| v.position[axis]).fold(start, f);
            let got = of(f32::max, f32::MIN) - of(f32::min, f32::MAX);
            assert!((got - want).abs() < 0.01, "{name}: axis {axis} is {got}, not {want}");
        }
    }

    #[test]
    fn shapes_face_outwards_and_have_their_size() {
        check("box", &rounded_box(0.78, 1.3, 0.3, 0.17, 0.05), [0.78, 1.3, 0.3]);
        check("thin box", &rounded_box(1.86, 0.8, 0.01, 0.17, 0.003), [1.86, 0.8, 0.01]);
        check("cylinder", &cylinder(0.3, 0.5, 0.02), [0.6, 0.5, 0.6]);
        check("sharp cylinder", &cylinder(0.078, 0.306, 0.004), [0.156, 0.306, 0.156]);
        check("ring", &torus(1.0, 0.1), [2.2, 2.2, 0.2]);
    }

    #[test]
    fn a_moved_and_stretched_mesh_still_faces_outwards() {
        let mut m = Mesh::default();
        m.append(&rounded_box(1.0, 1.0, 1.0, 0.1, 0.05), &(Mat4::rotation(0.4, 1.0, 0.2) * Mat4::scaling(2.0, 1.0, 0.5)));
        let first = m.vertices.len();
        m.append(&cylinder(0.2, 1.0, 0.02), &Mat4::translation(3.0, 0.0, 0.0));
        assert!(m.indices.iter().max().is_some_and(|i| (*i as usize) < m.vertices.len() && *i as usize > first));
        for t in m.indices.as_chunks::<3>().0 {
            let p = [0, 1, 2].map(|k| m.vertices[t[k] as usize]);
            assert!(dot(cross(sub(p[1].position, p[0].position), sub(p[2].position, p[0].position)), p[0].normal) > -1e-6);
        }
    }
}
