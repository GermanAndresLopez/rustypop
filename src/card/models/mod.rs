//! The devices. Each one is built once from code; how it stands at second `t` is a pure function of `t`.

mod usb;

use std::ops::Range;

use super::anim::FINAL;
use super::math::{Mat4, V3};
use super::mesh::{Mesh, Vertex};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Usb,
}

impl Kind {
    pub const ALL: [Kind; 1] = [Kind::Usb];

    pub fn id(self) -> &'static str {
        match self {
            Kind::Usb => "usb",
        }
    }

    pub fn named(id: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.id() == id)
    }

    fn finish(self) -> Finish {
        match self {
            Kind::Usb => CORAL,
        }
    }
}

/// The three colours of a device: its body, its dark parts and its light. 0xRRGGBB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Finish {
    pub body: u32,
    pub dark: u32,
    pub light: u32,
}

pub const CORAL: Finish = Finish { body: 0xf0604a, dark: 0x331516, light: 0xffd2a6 };

/// A colour as light: 0xRRGGBB without the sRGB curve.
pub fn linear(rgb: u32) -> V3 {
    [16, 8, 0].map(|s| {
        let c = ((rgb >> s) & 255) as f32 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    pub color: V3,
    pub roughness: f32,
    pub metal: f32,
    pub coat: f32,
    pub coat_roughness: f32,
    /// Shines by itself.
    pub glow: bool,
}

impl Material {
    fn new(rgb: u32, roughness: f32, metal: f32) -> Material {
        Material { color: linear(rgb), roughness, metal, coat: 0.0, coat_roughness: 0.0, glow: false }
    }
    fn gloss(rgb: u32) -> Material {
        Material { coat: 1.0, coat_roughness: 0.04, ..Material::new(rgb, 0.16, 0.0) }
    }
    fn matte(rgb: u32) -> Material {
        Material::new(rgb, 0.62, 0.0)
    }
    fn metal(rgb: u32) -> Material {
        Material::new(rgb, 0.24, 1.0)
    }
    fn satin(rgb: u32) -> Material {
        Material::new(rgb, 0.38, 0.92)
    }
    fn glow(rgb: u32, power: f32) -> Material {
        Material { color: linear(rgb).map(|c| c * power), glow: true, ..Material::new(0, 1.0, 0.0) }
    }
}

/// A part that moves as one piece.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Node {
    pub at: Mat4,
    pub visible: bool,
    pub opacity: f32,
}

impl Node {
    const STILL: Node = Node { at: Mat4::IDENTITY, visible: true, opacity: 1.0 };
}

/// All the triangles of one node and one material.
pub struct Batch {
    pub node: usize,
    pub material: Material,
    /// Drawn after the solid parts, and without a shadow.
    pub see_through: bool,
    pub indices: Range<u32>,
}

pub struct Model {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub batches: Vec<Batch>,
    nodes: usize,
    pose: fn(f32, &mut [Node]),
    /// How it is turned when it rests, in radians about x and y.
    pub tilt: f32,
    pub rest: f32,
    /// Brings the model to the middle and to the card's size.
    fit: Mat4,
    /// The lowest point and the width once it rests.
    pub foot: f32,
    pub span: f32,
}

impl Model {
    pub fn new(kind: Kind) -> Model {
        let finish = kind.finish();
        match kind {
            Kind::Usb => usb::build(&finish),
        }
    }

    /// How every part stands at second `t`.
    pub fn pose(&self, t: f32) -> Vec<Node> {
        let mut nodes = vec![Node::STILL; self.nodes];
        (self.pose)(t, &mut nodes);
        for n in &mut nodes {
            n.at = self.fit * n.at;
        }
        nodes
    }

    /// The box around everything visible at the end, seen through `m`.
    fn bounds(&self, m: &Mat4) -> (V3, V3) {
        let nodes = self.pose(FINAL);
        let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
        for b in self.batches.iter().filter(|b| nodes[b.node].visible) {
            let at = *m * nodes[b.node].at;
            for i in &self.indices[b.indices.start as usize..b.indices.end as usize] {
                let p = at.point(self.vertices[*i as usize].position);
                for a in 0..3 {
                    low[a] = low[a].min(p[a]);
                    high[a] = high[a].max(p[a]);
                }
            }
        }
        (low, high)
    }
}

/// Collects the parts of a model.
#[derive(Default)]
struct Builder {
    parts: Vec<(usize, Material, bool, Mesh)>,
}

impl Builder {
    fn add(&mut self, node: usize, material: Material, mesh: &Mesh, at: Mat4) {
        self.put(node, material, false, mesh, at);
    }

    fn add_see_through(&mut self, node: usize, material: Material, mesh: &Mesh, at: Mat4) {
        self.put(node, material, true, mesh, at);
    }

    fn put(&mut self, node: usize, material: Material, see_through: bool, mesh: &Mesh, at: Mat4) {
        let i = self.parts.iter().position(|p| (p.0, p.1, p.2) == (node, material, see_through)).unwrap_or_else(|| {
            self.parts.push((node, material, see_through, Mesh::default()));
            self.parts.len() - 1
        });
        self.parts[i].3.append(mesh, &at);
    }

    /// `fit` makes the model a little smaller or larger than the others.
    fn finish(self, tilt: f32, rest: f32, fit: f32, pose: fn(f32, &mut [Node])) -> Model {
        let nodes = self.parts.iter().map(|p| p.0 + 1).max().unwrap_or(0);
        let mut m = Model { vertices: vec![], indices: vec![], batches: vec![], nodes, pose, tilt, rest, fit: Mat4::IDENTITY, foot: 0.0, span: 0.0 };
        for (node, material, see_through, mesh) in self.parts {
            let (start, base) = (m.indices.len() as u32, m.vertices.len() as u32);
            m.vertices.extend(mesh.vertices);
            m.indices.extend(mesh.indices.iter().map(|i| i + base));
            m.batches.push(Batch { node, material, see_through, indices: start..m.indices.len() as u32 });
        }
        let (low, high) = m.bounds(&Mat4::IDENTITY);
        let [x, y, z] = [0, 1, 2].map(|a| high[a] - low[a]);
        let k = fit * 2.42 / (x * 0.88).max(y * 1.02).max(x.hypot(z) * 0.8);
        let [cx, cy, cz] = [0, 1, 2].map(|a| -(high[a] + low[a]) / 2.0 * k);
        m.fit = Mat4::translation(cx, cy, cz) * Mat4::scaling(k, k, k);
        let (low, high) = m.bounds(&Mat4::rotation(tilt, rest, 0.0));
        (m.foot, m.span) = (low[1], high[0] - low[0]);
        m
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_model_is_sound_at_every_moment() {
        for kind in Kind::ALL {
            assert_eq!(Kind::named(kind.id()), Some(kind));
            let m = Model::new(kind);
            assert!(m.indices.iter().all(|i| (*i as usize) < m.vertices.len()));
            for i in 0..=360 {
                let t = i as f32 / 60.0;
                let nodes = m.pose(t);
                assert_eq!(nodes, m.pose(t), "a pose depends on the time alone");
                for n in nodes {
                    assert!(n.at.0.iter().flatten().all(|v| v.is_finite()) && (0.0..=1.0).contains(&n.opacity), "{kind:?} at {t}");
                }
            }
            assert!(m.span > 0.5 && m.span < 3.5 && m.foot < 0.0, "{kind:?}: {} wide, foot at {}", m.span, m.foot);
        }
        assert_eq!(Kind::named("toaster"), None);
    }
}
