//! The devices. Each one is built once from code; how it stands at second `t` is a pure function of `t`.

mod buds;
mod drawing;
mod generic;
mod headset;
mod keyboard;
mod microphone;
mod monitor;
mod mouse;
mod gamepad;
mod pen;
mod phone;
mod printer;
mod scanner;
mod sd;
mod speaker;
mod ssd;
mod tablet;
mod usb;
mod watch;
mod webcam;
mod wheel;
mod wired;

use std::ops::Range;

use super::anim::FINAL;
use super::math::{Mat4, V3};
use super::mesh::{Mesh, Shapes, Vertex};
use crate::config::{ModelStyle, Tone};

/// What the models are written with.
mod prelude {
    pub use super::super::anim::{ease_in_out, ease_out, settle, unit};
    pub use super::super::math::Mat4;
    pub use super::{Builder, Material, Model, Node, Pattern, ScreenKind, at, place};
    pub use std::f32::consts::{FRAC_PI_2, PI, TAU};
}

pub fn at(x: f32, y: f32, z: f32) -> Mat4 {
    Mat4::translation(x, y, z)
}

/// At a place, turned about x, y and z.
pub fn place(p: V3, r: V3) -> Mat4 {
    Mat4::translation(p[0], p[1], p[2]) * Mat4::rotation(r[0], r[1], r[2])
}

macro_rules! kinds {
    ($($kind:ident $id:literal $module:ident $finish:ident),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
        pub enum Kind { $($kind),* }

        impl Kind {
            pub const ALL: &[Kind] = &[$(Kind::$kind),*];

            pub fn id(self) -> &'static str {
                match self { $(Kind::$kind => $id),* }
            }

            /// The colours it has when nobody chose others.
            pub fn finish(self) -> Finish {
                match self { $(Kind::$kind => $finish),* }
            }

            fn build(self, b: Builder) -> Model {
                match self { $(Kind::$kind => $module::build(b)),* }
            }
        }
    };
}

kinds! {
    Buds "buds" buds GREEN,
    Headset "headset" headset SILVER,
    Wired "wired" wired SILVER,
    Speaker "speaker" speaker GRAPHITE,
    Microphone "microphone" microphone GRAPHITE,
    Phone "phone" phone LILAC,
    Tablet "tablet" tablet BLUE,
    Watch "watch" watch CORAL,
    Keyboard "keyboard" keyboard SILVER,
    Mouse "mouse" mouse SAND,
    Gamepad "gamepad" gamepad LILAC,
    Wheel "wheel" wheel SILVER,
    Pen "pen" pen CORAL,
    Drawing "drawing" drawing SILVER,
    Usb "usb" usb CORAL,
    Sd "sd" sd BLUE,
    Ssd "ssd" ssd BLUE,
    Webcam "webcam" webcam GRAPHITE,
    Monitor "monitor" monitor SILVER,
    Printer "printer" printer SILVER,
    Scanner "scanner" scanner SILVER,
    Generic "generic" generic SILVER,
}

impl Kind {
    pub fn named(id: &str) -> Option<Kind> {
        Kind::ALL.iter().copied().find(|k| k.id() == id)
    }
}

/// The three colours of a device: its body, its dark parts and its light. 0xRRGGBB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Finish {
    pub body: u32,
    pub dark: u32,
    pub light: u32,
}

const fn finish(body: u32, dark: u32, light: u32) -> Finish {
    Finish { body, dark, light }
}

const GRAPHITE: Finish = finish(0x3b3c42, 0x141518, 0xff9d3c);
const SILVER: Finish = finish(0xe6e7eb, 0x26272c, 0x2f7bff);
const BLUE: Finish = finish(0x2c5ea8, 0x101d33, 0x79c7ff);
const CORAL: Finish = finish(0xf0604a, 0x331516, 0xffd2a6);
const GREEN: Finish = finish(0x3d7d5e, 0x12271f, 0xa6f0b6);
const LILAC: Finish = finish(0x9a84dc, 0x231c45, 0xffb0e4);
const SAND: Finish = finish(0xdbc4a0, 0x3a2f22, 0xff7a45);

impl Finish {
    pub fn of(tone: Tone) -> Finish {
        match tone {
            Tone::Graphite => GRAPHITE,
            Tone::Silver => SILVER,
            Tone::Blue => BLUE,
            Tone::Coral => CORAL,
            Tone::Green => GREEN,
            Tone::Lilac => LILAC,
            Tone::Sand => SAND,
        }
    }
}

/// A colour as light: 0xRRGGBB without the sRGB curve.
pub fn linear(rgb: u32) -> V3 {
    [16, 8, 0].map(|s| {
        let c = ((rgb >> s) & 255) as f32 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    })
}

/// A relief on the surface, repeated along its two directions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pattern {
    None,
    Weave(f32, f32),
    Grille(f32, f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    pub color: V3,
    pub roughness: f32,
    pub metal: f32,
    pub coat: f32,
    pub coat_roughness: f32,
    pub pattern: Pattern,
    /// Shines by itself.
    pub glow: bool,
    /// Shows the model's screen.
    pub screen: bool,
    /// Its keys go down in a wave (`uv` says where each one is).
    pub keys: bool,
    /// In the retro style: how much it mirrors, and whether it has a hard highlight.
    pub mirror: f32,
    pub shiny: bool,
}

impl Material {
    fn new(rgb: u32, roughness: f32, metal: f32) -> Material {
        Material {
            color: linear(rgb),
            roughness,
            metal,
            coat: 0.0,
            coat_roughness: 0.0,
            pattern: Pattern::None,
            glow: false,
            screen: false,
            keys: false,
            mirror: 0.05,
            shiny: false,
        }
    }
    pub fn plastic(rgb: u32) -> Material {
        Material::new(rgb, 0.3, 0.0)
    }
    pub fn gloss(rgb: u32) -> Material {
        Material { coat: 1.0, coat_roughness: 0.04, mirror: 0.13, shiny: true, ..Material::new(rgb, 0.16, 0.0) }
    }
    pub fn glass(rgb: u32) -> Material {
        Material { coat: 1.0, coat_roughness: 0.01, mirror: 0.13, shiny: true, ..Material::new(rgb, 0.04, 0.1) }
    }
    pub fn matte(rgb: u32) -> Material {
        Material::new(rgb, 0.62, 0.0)
    }
    pub fn rubber(rgb: u32) -> Material {
        Material::new(rgb, 0.88, 0.0)
    }
    pub fn fabric(rgb: u32, across: f32, along: f32) -> Material {
        Material { pattern: Pattern::Weave(across, along), ..Material::new(rgb, 0.95, 0.0) }
    }
    pub fn metal(rgb: u32) -> Material {
        Material { mirror: 0.5, shiny: true, ..Material::new(rgb, 0.24, 1.0) }
    }
    pub fn satin(rgb: u32) -> Material {
        Material { mirror: 0.13, shiny: true, ..Material::new(rgb, 0.38, 0.92) }
    }
    pub fn glow(rgb: u32, power: f32) -> Material {
        Material { color: linear(rgb).map(|c| c * power), glow: true, ..Material::new(0, 1.0, 0.0) }
    }
    pub fn screen() -> Material {
        Material { screen: true, ..Material::new(0, 1.0, 0.0) }
    }

    /// The same thing made of clay: pale, with only a breath of its colour.
    fn in_clay(self) -> Material {
        if self.glow {
            return self;
        }
        let c = if self.screen { linear(0x8d857c) } else { self.color };
        let light = (c.iter().fold(0.0f32, |a, b| a.max(*b)) + c.iter().fold(1.0f32, |a, b| a.min(*b))) / 2.0;
        let (pale, k) = (linear(0xf3eee8), 0.62 + 0.38 * (light * 1.9).min(1.0));
        Material { color: [0, 1, 2].map(|i| (pale[i] * 0.88 + c[i] * 0.12) * k), roughness: 0.96, metal: 0.0, coat: 0.0, pattern: Pattern::None, screen: false, ..self }
    }
}

/// A part that moves as one piece.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Node {
    pub at: Mat4,
    pub visible: bool,
    pub opacity: f32,
    /// How strongly its lights shine.
    pub power: f32,
    /// How much of it there is, from its beginning: a line that is being drawn.
    pub drawn: f32,
}

impl Node {
    const STILL: Node = Node { at: Mat4::IDENTITY, visible: true, opacity: 1.0, power: 1.0, drawn: 1.0 };
}

/// What a screen shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenKind {
    Phone,
    Tablet,
    Watch,
    Speaker,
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
    pub finish: Finish,
    pub screen: Option<ScreenKind>,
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
    pub fn new(kind: Kind, style: ModelStyle, tone: Option<Tone>) -> Model {
        kind.build(Builder { finish: tone.map_or_else(|| kind.finish(), Finish::of), shapes: Shapes { low: style == ModelStyle::Retro }, clay: style == ModelStyle::Clay, hologram: style == ModelStyle::Hologram, parts: vec![], screen: None })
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
pub struct Builder {
    pub finish: Finish,
    pub shapes: Shapes,
    clay: bool,
    pub hologram: bool,
    parts: Vec<(usize, Material, bool, Mesh)>,
    screen: Option<ScreenKind>,
}

impl Builder {
    pub fn add(&mut self, node: usize, material: Material, mesh: &Mesh, at: Mat4) {
        self.put(node, material, false, mesh, at);
    }

    pub fn add_see_through(&mut self, node: usize, material: Material, mesh: &Mesh, at: Mat4) {
        self.put(node, material, true, mesh, at);
    }

    pub fn add_screen(&mut self, node: usize, kind: ScreenKind, mesh: &Mesh, at: Mat4) {
        let lit = !self.clay && !self.hologram;
        self.screen = lit.then_some(kind);
        self.put(node, if self.hologram { Material::glass(0) } else { Material::screen() }, lit, mesh, at);
    }

    fn put(&mut self, node: usize, material: Material, see_through: bool, mesh: &Mesh, at: Mat4) {
        let material = if self.clay { material.in_clay() } else { material };
        let i = self.parts.iter().position(|p| (p.0, p.1, p.2) == (node, material, see_through)).unwrap_or_else(|| {
            self.parts.push((node, material, see_through, Mesh::default()));
            self.parts.len() - 1
        });
        self.parts[i].3.append(mesh, &at);
    }

    /// `fit` makes the model a little smaller or larger than the others.
    pub fn finish(self, tilt: f32, rest: f32, fit: f32, pose: fn(f32, &mut [Node])) -> Model {
        let nodes = self.parts.iter().map(|p| p.0 + 1).max().unwrap_or(0);
        let mut m = Model {
            vertices: vec![],
            indices: vec![],
            batches: vec![],
            finish: self.finish,
            screen: self.screen,
            nodes,
            pose,
            tilt,
            rest,
            fit: Mat4::IDENTITY,
            foot: 0.0,
            span: 0.0,
        };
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
    use super::super::mesh::tests::inside_out;
    use super::*;

    #[test]
    fn every_model_is_sound_in_every_style_at_every_moment() {
        for &kind in Kind::ALL {
            assert_eq!(Kind::named(kind.id()), Some(kind));
            for style in [ModelStyle::Premium, ModelStyle::Retro, ModelStyle::Clay, ModelStyle::Hologram] {
                let m = Model::new(kind, style, None);
                assert!(m.indices.iter().all(|i| (*i as usize) < m.vertices.len()));
                for b in &m.batches {
                    let wrong = inside_out(&m.vertices, &m.indices[b.indices.start as usize..b.indices.end as usize]);
                    assert!(wrong < 0.02, "{kind:?} {style:?}: {wrong} of node {} faces inwards", b.node);
                }
                for i in 0..=120 {
                    let t = i as f32 / 20.0;
                    let nodes = m.pose(t);
                    assert_eq!(nodes, m.pose(t), "a pose depends on the time alone");
                    for n in nodes {
                        assert!(n.at.0.iter().flatten().all(|v| v.is_finite()) && (0.0..=1.0).contains(&n.opacity) && (0.0..=1.0).contains(&n.drawn), "{kind:?} at {t}");
                    }
                }
                assert!(m.span > 0.5 && m.span < 3.5 && m.foot < 0.0, "{kind:?}: {} wide, foot at {}", m.span, m.foot);
            }
        }
        assert_eq!(Kind::named("toaster"), None);
    }

    #[test]
    fn models_stay_light() {
        for &kind in Kind::ALL {
            let n = Model::new(kind, ModelStyle::Premium, None).indices.len() / 3;
            assert!(n < 90_000, "{kind:?} has {n} triangles");
        }
    }
}
