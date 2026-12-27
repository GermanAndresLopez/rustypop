//! Shapes made by code: rounded plates, bodies of revolution, rings, tubes and pebbles.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use super::math::{Mat4, V3, cross, normalize, scale, sub};

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Vertex {
    pub position: V3,
    pub normal: V3,
    /// Where it lies on a pattern or a screen.
    pub uv: [f32; 2],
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
        self.vertices.extend(other.vertices.iter().map(|v| Vertex { position: at.point(v.position), normal: normalize(normals.point(v.normal)), uv: v.uv }));
        self.indices.extend(other.indices.iter().map(|i| i + first));
    }

    fn vertex(&mut self, position: V3, normal: V3, uv: [f32; 2]) -> u32 {
        self.vertices.push(Vertex { position, normal, uv });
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

    /// A flat lid over the closed row of `n` vertices at `first`, seen from the side `normal` points to.
    fn lid(&mut self, first: u32, n: u32, normal: V3) {
        let row: Vec<V3> = (first..first + n).map(|i| self.vertices[i as usize].position).collect();
        let centre = scale(row.iter().fold([0.0; 3], |a, p| [a[0] + p[0], a[1] + p[1], a[2] + p[2]]), 1.0 / n as f32);
        let turn = cross(sub(row[0], centre), sub(row[1], centre));
        let same = turn[0] * normal[0] + turn[1] * normal[1] + turn[2] * normal[2] > 0.0;
        let c = self.vertex(centre, normal, [0.0; 2]);
        let at = self.vertices.len() as u32;
        for p in row {
            self.vertex(p, normal, [0.0; 2]);
        }
        for i in 0..n {
            let (a, b) = (at + i, at + (i + 1) % n);
            self.indices.extend(if same { [c, a, b] } else { [c, b, a] });
        }
    }

    /// Smooth normals from the triangles around each vertex.
    fn smooth(&mut self) {
        let mut sums = vec![[0.0f32; 3]; self.vertices.len()];
        for t in self.indices.as_chunks::<3>().0 {
            let p = t.map(|i| self.vertices[i as usize].position);
            let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
            for i in t {
                for a in 0..3 {
                    sums[*i as usize][a] += n[a];
                }
            }
        }
        for (v, n) in self.vertices.iter_mut().zip(sums) {
            v.normal = normalize(n);
        }
    }

    pub fn set_uv(mut self, uv: [f32; 2]) -> Mesh {
        self.vertices.iter_mut().for_each(|v| v.uv = uv);
        self
    }
}

/// A closed outline of lines and curves.
pub struct Outline {
    points: Vec<[f32; 2]>,
    steps: usize,
}

impl Outline {
    pub fn new(x: f32, y: f32, steps: usize) -> Outline {
        Outline { points: vec![[x, y]], steps }
    }

    pub fn line(mut self, x: f32, y: f32) -> Outline {
        self.points.push([x, y]);
        self
    }

    pub fn curve(mut self, a: [f32; 2], b: [f32; 2], to: [f32; 2]) -> Outline {
        let from = self.points[self.points.len() - 1];
        for i in 1..=self.steps {
            let t = i as f32 / self.steps as f32;
            let u = 1.0 - t;
            let f = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            self.points.push([0, 1].map(|k| f[0] * from[k] + f[1] * a[k] + f[2] * b[k] + f[3] * to[k]));
        }
        self
    }

    /// The points counter-clockwise, without repeated ones.
    fn done(self) -> Vec<[f32; 2]> {
        let mut out: Vec<[f32; 2]> = Vec::with_capacity(self.points.len());
        let apart = |a: &[f32; 2], b: &[f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) > 1e-5;
        for p in self.points {
            if out.last().is_none_or(|l| apart(l, &p)) {
                out.push(p);
            }
        }
        if out.len() > 1 && !apart(&out[0], &out[out.len() - 1]) {
            out.pop();
        }
        if area(&out) < 0.0 {
            out.reverse();
        }
        out
    }
}

fn area(p: &[[f32; 2]]) -> f32 {
    (0..p.len()).map(|i| (p[i], p[(i + 1) % p.len()])).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f32>() / 2.0
}

/// Cuts a simple counter-clockwise outline into triangles.
fn triangles(p: &[[f32; 2]]) -> Vec<[usize; 3]> {
    let turn = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let mut left: Vec<usize> = (0..p.len()).collect();
    let mut out = Vec::with_capacity(p.len());
    while left.len() > 3 {
        let n = left.len();
        let ear = (0..n).find(|&i| {
            let (a, b, c) = (left[(i + n - 1) % n], left[i], left[(i + 1) % n]);
            turn(p[a], p[b], p[c]) > 0.0
                && !left.iter().any(|&q| q != a && q != b && q != c && turn(p[a], p[b], p[q]) >= 0.0 && turn(p[b], p[c], p[q]) >= 0.0 && turn(p[c], p[a], p[q]) >= 0.0)
        });
        // Rounding can leave no perfect ear: any corner is then as good.
        let i = ear.unwrap_or(0);
        out.push([left[(i + n - 1) % n], left[i], left[(i + 1) % n]]);
        left.remove(i);
    }
    if left.len() == 3 {
        out.push([left[0], left[1], left[2]]);
    }
    out
}

/// A curve through points, `steps` pieces between each two.
fn spline<const N: usize>(p: &[[f32; N]], steps: usize) -> Vec<[f32; N]> {
    let at = |i: isize| p[i.clamp(0, p.len() as isize - 1) as usize];
    let mut out = Vec::with_capacity((p.len() - 1) * steps + 1);
    for i in 0..p.len() as isize - 1 {
        let q = [at(i - 1), at(i), at(i + 1), at(i + 2)];
        for s in 0..steps {
            let t = s as f32 / steps as f32;
            out.push(std::array::from_fn(|k| {
                let (v0, v1) = ((q[2][k] - q[0][k]) / 2.0, (q[3][k] - q[1][k]) / 2.0);
                let (a, b) = (q[1][k], q[2][k]);
                ((2.0 * a - 2.0 * b + v0 + v1) * t + (-3.0 * a + 3.0 * b - 2.0 * v0 - v1)) * t * t + v0 * t + a
            }));
        }
    }
    out.push(at(p.len() as isize - 1));
    out
}

/// Makes shapes: fine ones, or with few corners for the retro style.
#[derive(Clone, Copy, Debug)]
pub struct Shapes {
    pub low: bool,
}

/// Bends a point of a pebble.
pub type Warp = fn(V3) -> V3;

impl Shapes {
    fn sides(self, r: f32) -> u32 {
        if self.low { ((5.0 + r * 5.0).round() as u32).clamp(5, 10) } else { ((r * 160.0) as u32).clamp(14, 72) }
    }

    /// How many pieces a curve of an outline gets.
    pub fn curve_steps(self) -> usize {
        if self.low { 2 } else { 10 }
    }

    /// The outline of a rounded rectangle with soft, continuous corners.
    fn plate(self, w: f32, h: f32, r: f32) -> Vec<[f32; 2]> {
        let q = (r * 1.32).min(w / 2.0).min(h / 2.0);
        let (x, y, k) = (w / 2.0, h / 2.0, 0.33 * q);
        Outline::new(x, y - q, self.curve_steps())
            .curve([x, y - k], [x - k, y], [x - q, y])
            .line(-x + q, y)
            .curve([-x + k, y], [-x, y - k], [-x, y - q])
            .line(-x, -y + q)
            .curve([-x, -y + k], [-x + k, -y], [-x + q, -y])
            .line(x - q, -y)
            .curve([x - k, -y], [x, -y + k], [x, -y + q])
            .done()
    }

    /// Gives an outline the depth `d`, with edges rounded by `b`.
    pub fn extrude(self, outline: Outline, d: f32, b: f32) -> Mesh {
        self.thicken(&outline.done(), d, b)
    }

    fn thicken(self, outline: &[[f32; 2]], d: f32, b: f32) -> Mesh {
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
        let steps = match b {
            _ if self.low => 1,
            _ if b < 0.012 => 2,
            _ if b < 0.035 => 4,
            _ => 8,
        };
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
                let at = [p[0] - m[0] * long * inset, p[1] - m[1] * long * inset];
                mesh.vertex([at[0], at[1], z], normal, at);
            }
            first
        };
        for side in 0..2 {
            for i in 0..=steps {
                // The two rings at the widest place lie at different depths: a hair to either side of it.
                let nudge = if side == 0 && i == steps { -1e-4 } else if side == 1 && i == 0 { 1e-4 } else { 0.0 };
                ring(&mut mesh, (side as f32 + i as f32 / steps as f32) * PI / 2.0 + nudge, false);
            }
        }
        mesh.grid(0, 2 * (steps + 1), n as u32, true);
        let front = ring(&mut mesh, 0.0, true);
        let back = ring(&mut mesh, PI, true);
        let inner: Vec<[f32; 2]> = mesh.vertices[front as usize..back as usize].iter().map(|v| [v.position[0], v.position[1]]).collect();
        for [a, b, c] in triangles(&inner) {
            let [a, b, c] = [a, b, c].map(|i| i as u32);
            mesh.indices.extend([front + a, front + b, front + c, back + a, back + c, back + b]);
        }
        mesh
    }

    /// A box with rounded corners in the xy plane (radius `r`) and rounded edges (`b`).
    pub fn block(self, w: f32, h: f32, d: f32, r: f32, b: f32) -> Mesh {
        self.thicken(&self.plate(w, h, r), d, b)
    }

    /// A screen: flat, looking along z, its picture from corner to corner.
    pub fn sheet(self, w: f32, h: f32, r: f32) -> Mesh {
        Self::flat(&self.plate(w, h, r), w, h)
    }

    /// A round screen.
    pub fn disc(self, r: f32) -> Mesh {
        let n = self.sides(r);
        let rim: Vec<[f32; 2]> = (0..n).map(|i| (i as f32 / n as f32 * TAU).sin_cos()).map(|(s, c)| [r * c, r * s]).collect();
        Self::flat(&rim, 2.0 * r, 2.0 * r)
    }

    fn flat(outline: &[[f32; 2]], w: f32, h: f32) -> Mesh {
        let mut m = Mesh::default();
        for p in outline {
            m.vertex([p[0], p[1], 0.0], [0.0, 0.0, 1.0], [p[0] / w + 0.5, 0.5 - p[1] / h]);
        }
        m.indices = triangles(outline).into_iter().flatten().map(|i| i as u32).collect();
        m
    }

    /// Turns a profile of (radius, height) points about the y axis. Bends sharper than about 40 degrees stay sharp.
    pub fn lathe(self, profile: &[[f32; 2]]) -> Mesh {
        let mut profile = profile.to_vec();
        if area(&profile) < 0.0 {
            profile.reverse();
        }
        let normals: Vec<[f32; 2]> = profile
            .windows(2)
            .map(|p| {
                let (x, y) = (p[1][0] - p[0][0], p[1][1] - p[0][1]);
                let len = x.hypot(y).max(1e-9);
                [y / len, -x / len]
            })
            .collect();
        let sides = self.sides(profile.iter().map(|p| p[0]).fold(0.0, f32::max));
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
            let part = |k: usize| k as f32 / normals.len() as f32;
            // From the top down, so that the rows turn the way `grid` wants them.
            for (p, m, v) in [(profile[i + 1], blend(normals.get(i + 1)), part(i + 1)), (profile[i], blend(i.checked_sub(1).and_then(|j| normals.get(j))), part(i))] {
                // One column more than there are sides: the pattern on it ends where it began.
                for s in 0..=sides {
                    let (sin, cos) = (s as f32 / sides as f32 * TAU).sin_cos();
                    mesh.vertex([p[0] * cos, p[1], -p[0] * sin], [m[0] * cos, m[1], -m[0] * sin], [s as f32 / sides as f32, v]);
                }
            }
            mesh.grid(first, 2, sides + 1, false);
        }
        mesh
    }

    /// The same through a soft curve.
    pub fn soft_lathe(self, profile: &[[f32; 2]]) -> Mesh {
        if self.low {
            return self.lathe(profile);
        }
        let mut soft = spline(profile, 4);
        soft.iter_mut().for_each(|p| p[0] = p[0].max(0.0));
        self.lathe(&soft)
    }

    /// A disc or rod about the y axis, its edges broken by `b`.
    pub fn rod(self, r: f32, h: f32, b: f32) -> Mesh {
        let (y, k) = (h / 2.0, b * 0.3);
        self.lathe(&[[0.0, -y], [r - b, -y], [r - k, -y + k], [r, -y + b], [r, y - b], [r - k, y - k], [r - b, y], [0.0, y]])
    }

    /// A rod with round ends; `len` is the straight part.
    pub fn capsule(self, r: f32, len: f32) -> Mesh {
        let n = if self.low { 2 } else { 8 };
        let arc = |from: f32, y: f32| (0..=n).map(move |i| (from + i as f32 / n as f32 * FRAC_PI_2).sin_cos()).map(move |(s, c)| [(r * c).max(0.0), y + r * s]);
        let profile: Vec<[f32; 2]> = arc(-FRAC_PI_2, -len / 2.0).chain(arc(0.0, len / 2.0)).collect();
        self.lathe(&profile)
    }

    /// A ring in the xy plane, or the first `part` radians of one.
    pub fn ring(self, radius: f32, tube: f32, part: f32) -> Mesh {
        let whole = part > TAU - 1e-3;
        let (full, across) = if self.low { (self.sides(radius) + 4, 4) } else { (((radius * 110.0) as u32).clamp(28, 96), ((tube * 300.0) as u32).clamp(6, 20)) };
        let around = ((full as f32 * part / TAU).ceil() as u32).max(3);
        let mut mesh = Mesh::default();
        for j in 0..=across {
            // Backwards, so that the rows turn the way `grid` wants them.
            let v = 1.0 - j as f32 / across as f32;
            let (sv, cv) = (v * TAU).sin_cos();
            for i in 0..=around {
                let u = i as f32 / around as f32;
                let (su, cu) = (u * part).sin_cos();
                let r = radius + tube * cv;
                mesh.vertex([r * cu, r * su, tube * sv], [cv * cu, cv * su, sv], [u, v]);
            }
        }
        mesh.grid(0, across + 1, around + 1, false);
        if !whole {
            for (i, way) in [(0, -1.0f32), (around, 1.0)] {
                let row: Vec<V3> = (0..across).map(|j| mesh.vertices[(j * (around + 1) + i) as usize].position).collect();
                let (s, c) = (i as f32 / around as f32 * part).sin_cos();
                let first = mesh.vertices.len() as u32;
                let normal = [-s * way, c * way, 0.0];
                for p in row {
                    mesh.vertex(p, normal, [0.0; 2]);
                }
                mesh.lid(first, across, normal);
            }
        }
        mesh
    }

    /// A round tube through the points; `soft` rounds the way between them.
    pub fn tube(self, points: &[V3], r: f32, soft: bool) -> Mesh {
        let path = if soft { spline(points, if self.low { 2 } else { 8 }) } else { points.to_vec() };
        let around = if self.low { 5 } else { ((r * 300.0) as u32).clamp(6, 16) };
        let last = path.len() - 1;
        let way = |i: usize| normalize(sub(path[(i + 1).min(last)], path[i.saturating_sub(1)]));
        let mut mesh = Mesh::default();
        // A side direction that is carried along, so that the tube does not twist.
        let mut side = normalize(cross(way(0), if way(0)[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] }));
        for (i, p) in path.iter().enumerate() {
            let t = way(i);
            let up = normalize(cross(t, side));
            side = cross(up, t);
            for k in 0..around {
                let (s, c) = (k as f32 / around as f32 * TAU).sin_cos();
                let n = [0, 1, 2].map(|a| side[a] * c + up[a] * s);
                mesh.vertex([0, 1, 2].map(|a| p[a] + n[a] * r), n, [i as f32 / last as f32, k as f32 / around as f32]);
            }
        }
        mesh.grid(0, path.len() as u32, around, true);
        // The rows run along the tube here: turned the other way round.
        for t in mesh.indices.as_chunks_mut::<3>().0 {
            t.swap(1, 2);
        }
        mesh.lid(0, around, scale(way(0), -1.0));
        mesh.lid(last as u32 * around, around, way(last));
        mesh
    }

    /// A strap: a flat band along points in the yz plane that grows narrower towards its end.
    pub fn strap(self, points: &[[f32; 2]], width: f32, thick: f32, taper: f32) -> Mesh {
        let path = spline(points, if self.low { 1 } else { 4 });
        let around = if self.low { 8 } else { 32 };
        let last = path.len() - 1;
        let mut mesh = Mesh::default();
        for (i, p) in path.iter().enumerate() {
            let (a, b) = (path[i.saturating_sub(1)], path[(i + 1).min(last)]);
            let t = normalize([0.0, b[0] - a[0], b[1] - a[1]]);
            let up = cross(t, [1.0, 0.0, 0.0]);
            let w = width / 2.0 * (1.0 - taper * i as f32 / last as f32);
            for k in 0..around {
                let (s, c) = (k as f32 / around as f32 * TAU).sin_cos();
                // Between an ellipse and a box.
                let (x, y) = (w * c.signum() * c.abs().sqrt(), thick / 2.0 * s.signum() * s.abs().sqrt());
                mesh.vertex([x, p[0] + up[1] * y, p[1] + up[2] * y], [0.0; 3], [0.0; 2]);
            }
        }
        mesh.grid(0, path.len() as u32, around, true);
        let probe = mesh.indices[..3].iter().map(|i| mesh.vertices[*i as usize].position).collect::<Vec<_>>();
        let out = cross(sub(probe[1], probe[0]), sub(probe[2], probe[0]));
        let middle = [0.0, path[0][0], path[0][1]];
        let from_middle = sub(probe[0], middle);
        if out[0] * from_middle[0] + out[1] * from_middle[1] + out[2] * from_middle[2] < 0.0 {
            for t in mesh.indices.as_chunks_mut::<3>().0 {
                t.swap(1, 2);
            }
        }
        mesh.smooth();
        let end = |i: usize, j: usize| normalize([0.0, path[i][0] - path[j][0], path[i][1] - path[j][1]]);
        mesh.lid(0, around, end(0, 1));
        mesh.lid(last as u32 * around, around, end(last, last - 1));
        mesh
    }

    /// A pebble: an ellipsoid that can be nearer to a box (`e1` from the side, `e2` from above; 1 is an ellipsoid), cut flat below the
    /// angle `from` and above `to`.
    pub fn pebble(self, size: V3, e1: f32, e2: f32, from: f32, to: f32, warp: Option<Warp>) -> Mesh {
        let [w, h, d] = size;
        let big = w.max(h).max(d);
        let (around, full) = match big {
            _ if self.low => (12, 6),
            _ if big > 1.2 => (72, 36),
            _ if big > 0.6 => (48, 24),
            _ if big > 0.3 => (36, 18),
            _ => (24, 12),
        };
        let rows = ((full as f32 * (to - from) / PI).round() as u32).max(3);
        let bend = |v: f32, e: f32| v.signum() * v.abs().powf(e);
        let mut mesh = Mesh::default();
        for j in 0..=rows {
            let (sv, cv) = (from + (to - from) * j as f32 / rows as f32).sin_cos();
            let cv = cv.max(0.0);
            for i in 0..around {
                let (su, cu) = (i as f32 / around as f32 * TAU).sin_cos();
                let p = [w / 2.0 * bend(cv, e1) * bend(cu, e2), h / 2.0 * bend(sv, e1), d / 2.0 * bend(cv, e1) * bend(su, e2)];
                mesh.vertex(warp.map_or(p, |f| f(p)), [0.0; 3], [i as f32 / around as f32 * 2.0, j as f32 / rows as f32]);
            }
        }
        mesh.grid(0, rows + 1, around, true);
        mesh.smooth();
        for (row, cut, y) in [(0, from > -1.5, -1.0), (rows * around, to < 1.5, 1.0)] {
            if cut {
                mesh.lid(row, around, [0.0, y, 0.0]);
            } else {
                // At the pole all corners fall together.
                for v in &mut mesh.vertices[row as usize..(row + around) as usize] {
                    v.normal = [0.0, y, 0.0];
                }
            }
        }
        mesh
    }

    /// A whole pebble.
    pub fn stone(self, w: f32, h: f32, d: f32, e1: f32, e2: f32) -> Mesh {
        self.pebble([w, h, d], e1, e2, -FRAC_PI_2, FRAC_PI_2, None)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::card::math::dot;

    /// The part of the surface whose triangles look the other way than their normals.
    pub fn inside_out(vertices: &[Vertex], indices: &[u32]) -> f32 {
        let (mut wrong, mut all) = (0.0, 0.0);
        for t in indices.as_chunks::<3>().0 {
            let p = t.map(|i| vertices[i as usize]);
            let face = cross(sub(p[1].position, p[0].position), sub(p[2].position, p[0].position));
            let size = dot(face, face).sqrt();
            all += size;
            if p.iter().map(|v| dot(face, v.normal)).sum::<f32>() < 0.0 {
                wrong += size;
            }
        }
        wrong / all
    }

    fn check(name: &str, m: &Mesh, size: V3) {
        assert!(m.vertices.iter().all(|v| (dot(v.normal, v.normal) - 1.0).abs() < 1e-3), "{name}: a normal is not of length one");
        let wrong = inside_out(&m.vertices, &m.indices);
        assert!(wrong < 0.002, "{name}: {wrong} of it faces inwards");
        for (axis, want) in size.iter().enumerate() {
            let of = |f: fn(f32, f32) -> f32, start| m.vertices.iter().map(|v| v.position[axis]).fold(start, f);
            let got = of(f32::max, f32::MIN) - of(f32::min, f32::MAX);
            assert!((got - want).abs() < 0.02, "{name}: axis {axis} is {got}, not {want}");
        }
    }

    #[test]
    fn shapes_face_outwards_and_have_their_size() {
        let s = Shapes { low: false };
        check("block", &s.block(0.78, 1.3, 0.3, 0.17, 0.05), [0.78, 1.3, 0.3]);
        check("thin block", &s.block(1.86, 0.8, 0.01, 0.17, 0.003), [1.86, 0.8, 0.01]);
        check("rod", &s.rod(0.3, 0.5, 0.02), [0.6, 0.5, 0.6]);
        check("capsule", &s.capsule(0.1, 0.4), [0.2, 0.6, 0.2]);
        check("ring", &s.ring(1.0, 0.1, TAU), [2.2, 2.2, 0.2]);
        check("half ring", &s.ring(1.0, 0.1, PI), [2.2, 1.1, 0.2]);
        check("tube", &s.tube(&[[0.0; 3], [0.0, 0.5, 0.0], [0.0, 1.0, 0.0]], 0.1, true), [0.2, 1.0, 0.2]);
        check("strap", &s.strap(&[[0.0, 0.0], [0.5, 0.0], [1.0, 0.0]], 0.8, 0.1, 0.2), [0.8, 1.0, 0.1]);
        check("strap down", &s.strap(&[[0.0, 0.0], [-0.5, 0.0], [-1.0, 0.0]], 0.8, 0.1, 0.2), [0.8, 1.0, 0.1]);
        check("stone", &s.stone(1.0, 0.5, 0.8, 0.6, 0.7), [1.0, 0.5, 0.8]);
        check("cut stone", &s.pebble([1.0, 1.0, 1.0], 0.6, 0.7, 0.0, FRAC_PI_2, None), [1.0, 0.5, 1.0]);
        check("sheet", &s.sheet(1.0, 2.0, 0.2), [1.0, 2.0, 0.0]);
        check("disc", &s.disc(0.5), [1.0, 1.0, 0.0]);
        let low = Shapes { low: true };
        assert!(low.block(1.0, 1.0, 1.0, 0.2, 0.05).indices.len() * 4 < s.block(1.0, 1.0, 1.0, 0.2, 0.05).indices.len());
    }

    #[test]
    fn an_outline_with_hollows_is_filled_exactly() {
        // A cross, given clockwise.
        let p = Outline::new(-1.0, 3.0, 1).line(1.0, 3.0).line(1.0, 1.0).line(3.0, 1.0).line(3.0, -1.0).line(1.0, -1.0).line(1.0, -3.0).line(-1.0, -3.0).line(-1.0, -1.0).line(-3.0, -1.0).line(-3.0, 1.0).line(-1.0, 1.0).done();
        assert!((area(&p) - 20.0).abs() < 1e-4);
        let cut = triangles(&p);
        assert_eq!(cut.len(), p.len() - 2);
        let sum: f32 = cut.iter().map(|t| area(&t.map(|i| p[i]))).sum();
        assert!((sum - 20.0).abs() < 1e-3);
    }

    #[test]
    fn a_moved_and_stretched_mesh_still_faces_outwards() {
        let s = Shapes { low: false };
        let mut m = Mesh::default();
        m.append(&s.block(1.0, 1.0, 1.0, 0.1, 0.05), &(Mat4::rotation(0.4, 1.0, 0.2) * Mat4::scaling(2.0, 1.0, 0.5)));
        m.append(&s.rod(0.2, 1.0, 0.02), &Mat4::translation(3.0, 0.0, 0.0));
        assert!(inside_out(&m.vertices, &m.indices) < 1e-4);
    }
}
