//! Draws one device in 3D into a texture of its own, which the painter lays on the card.

use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D::{D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP, D3D_SRV_DIMENSION_TEXTURE2D};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{Result, s};

use super::anim::{ease_out, unit};
use super::gpu::{Gpu, given};
use super::math::{Mat4, V3, normalize};
use super::mesh::Vertex;
use super::models::{Batch, Kind, Model, Pattern, linear};
use super::screen::Screen;
use super::studio;
use crate::config::{ModelStyle, Tone};

const SHADOW_SIZE: u32 = 1024;
const EYE: V3 = [0.0, 0.75, 8.6];
const KEY_LIGHT: V3 = [-2.4, 5.0, 4.0];
const COLOR: DXGI_FORMAT = DXGI_FORMAT_R8G8B8A8_UNORM;

#[repr(C)]
#[derive(Clone, Copy)]
struct Frame {
    view_proj: Mat4,
    light_view_proj: Mat4,
    eye: V3,
    exposure: f32,
    key_dir: V3,
    key_power: f32,
    diffuse: [[f32; 4]; 9],
    time: f32,
    snap: f32,
    ink: f32,
    unused: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Draw {
    world: Mat4,
    normal_world: Mat4,
    color: [f32; 4],
    material: [f32; 4],
    flags: [f32; 4],
    pattern: [f32; 4],
}

/// The moment to draw.
#[derive(Clone, Copy, Debug)]
pub struct Shot {
    /// The model's second.
    pub time: f32,
    /// Shows it at rest: no turning in, no swaying.
    pub still: bool,
    /// Turned by hand, in radians.
    pub spin: f32,
}

struct Target {
    color: ID3D11Texture2D,
    color_view: ID3D11RenderTargetView,
    depth_view: ID3D11DepthStencilView,
    size: [u32; 2],
}

pub struct Scene {
    model: Model,
    style: ModelStyle,
    /// The hologram is drawn dark, for a light card.
    ink: bool,
    screen: Option<Screen>,
    vertices: ID3D11Buffer,
    indices: ID3D11Buffer,
    frame: ID3D11Buffer,
    draw: ID3D11Buffer,
    vs_model: ID3D11VertexShader,
    ps_model: ID3D11PixelShader,
    vs_depth: ID3D11VertexShader,
    vs_ground: ID3D11VertexShader,
    ps_ground: ID3D11PixelShader,
    layout: ID3D11InputLayout,
    studio: ID3D11ShaderResourceView,
    diffuse: [V3; 9],
    shadow_view: ID3D11DepthStencilView,
    shadow_map: ID3D11ShaderResourceView,
    samplers: [Option<ID3D11SamplerState>; 2],
    raster: ID3D11RasterizerState,
    both_sides: ID3D11RasterizerState,
    solid: ID3D11BlendState,
    over: ID3D11BlendState,
    depth_write: ID3D11DepthStencilState,
    depth_read: ID3D11DepthStencilState,
    target: Target,
    /// The finished picture, premultiplied.
    pub picture: ID3D11Texture2D,
}

macro_rules! shader {
    ($name:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/", $name, ".cso"))
    };
}

fn texture(gpu: &Gpu, desc: &D3D11_TEXTURE2D_DESC) -> Result<ID3D11Texture2D> {
    let mut out = None;
    // SAFETY: only the description is read; the texture starts empty.
    unsafe { gpu.device.CreateTexture2D(desc, None, Some(&mut out))? };
    given(out)
}

impl Scene {
    /// `size` is the picture's, in pixels.
    pub fn new(gpu: &Gpu, kind: Kind, style: ModelStyle, tone: Option<Tone>, ink: bool, size: [u32; 2]) -> Result<Scene> {
        let model = Model::new(kind, style, tone);
        let screen = model.screen.map(|s| Screen::new(gpu, s, model.finish, size[1])).transpose()?;
        let light = studio::build();
        let d = &gpu.device;
        // SAFETY: creation calls on a live device. The bytecode was made by build.rs for these stages; every description and
        // out-pointer lives until its call returns.
        unsafe {
            let (mut vs_model, mut ps_model, mut vs_depth, mut vs_ground, mut ps_ground, mut layout) = (None, None, None, None, None, None);
            d.CreateVertexShader(shader!("vs_model"), None, Some(&mut vs_model))?;
            let pixels: &[u8] = match style {
                ModelStyle::Premium | ModelStyle::Clay => shader!("ps_model"),
                ModelStyle::Retro => shader!("ps_retro"),
                ModelStyle::Hologram => shader!("ps_hologram"),
            };
            d.CreatePixelShader(pixels, None, Some(&mut ps_model))?;
            d.CreateVertexShader(shader!("vs_depth"), None, Some(&mut vs_depth))?;
            d.CreateVertexShader(shader!("vs_ground"), None, Some(&mut vs_ground))?;
            d.CreatePixelShader(shader!("ps_ground"), None, Some(&mut ps_ground))?;
            let element = |name, offset, format| D3D11_INPUT_ELEMENT_DESC {
                SemanticName: name,
                Format: format,
                AlignedByteOffset: offset,
                InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
                ..Default::default()
            };
            d.CreateInputLayout(&[element(s!("POSITION"), 0, DXGI_FORMAT_R32G32B32_FLOAT), element(s!("NORMAL"), 12, DXGI_FORMAT_R32G32B32_FLOAT), element(s!("TEXCOORD"), 24, DXGI_FORMAT_R32G32_FLOAT)], shader!("vs_model"), Some(&mut layout))?;

            let shadow = texture(
                gpu,
                &D3D11_TEXTURE2D_DESC {
                    Width: SHADOW_SIZE,
                    Height: SHADOW_SIZE,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_R16_TYPELESS,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    BindFlags: (D3D11_BIND_DEPTH_STENCIL.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                    ..Default::default()
                },
            )?;
            let (mut shadow_view, mut shadow_map) = (None, None);
            let view = D3D11_DEPTH_STENCIL_VIEW_DESC { Format: DXGI_FORMAT_D16_UNORM, ViewDimension: D3D11_DSV_DIMENSION_TEXTURE2D, ..Default::default() };
            d.CreateDepthStencilView(&shadow, Some(&view), Some(&mut shadow_view))?;
            let mut view = D3D11_SHADER_RESOURCE_VIEW_DESC { Format: DXGI_FORMAT_R16_UNORM, ViewDimension: D3D_SRV_DIMENSION_TEXTURE2D, ..Default::default() };
            view.Anonymous.Texture2D = D3D11_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1 };
            d.CreateShaderResourceView(&shadow, Some(&view), Some(&mut shadow_map))?;

            let sampler = |filter, address, compare| {
                let desc = D3D11_SAMPLER_DESC {
                    Filter: filter,
                    AddressU: address,
                    AddressV: address,
                    AddressW: address,
                    ComparisonFunc: compare,
                    MaxLOD: f32::MAX,
                    ..Default::default()
                };
                let mut out = None;
                d.CreateSamplerState(&desc, Some(&mut out))?;
                Ok::<_, windows::core::Error>(out)
            };
            let samplers = [
                sampler(D3D11_FILTER_MIN_MAG_MIP_LINEAR, D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_COMPARISON_NEVER)?,
                sampler(D3D11_FILTER_COMPARISON_MIN_MAG_LINEAR_MIP_POINT, D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_COMPARISON_LESS_EQUAL)?,
            ];
            let raster = |cull| {
                let desc = D3D11_RASTERIZER_DESC {
                FillMode: D3D11_FILL_SOLID,
                CullMode: cull,
                FrontCounterClockwise: true.into(),
                DepthClipEnable: true.into(),
                MultisampleEnable: true.into(),
                ..Default::default()
                };
                let mut out = None;
                d.CreateRasterizerState(&desc, Some(&mut out))?;
                given(out)
            };
            let depth = |mask| {
                let desc = D3D11_DEPTH_STENCIL_DESC { DepthEnable: true.into(), DepthWriteMask: mask, DepthFunc: D3D11_COMPARISON_LESS_EQUAL, ..Default::default() };
                let mut out = None;
                d.CreateDepthStencilState(&desc, Some(&mut out))?;
                given(out)
            };

            let size = size.map(|v| v.max(1));
            let flat = |format, samples, bind: D3D11_BIND_FLAG| D3D11_TEXTURE2D_DESC {
                Width: size[0],
                Height: size[1],
                MipLevels: 1,
                ArraySize: 1,
                Format: format,
                SampleDesc: DXGI_SAMPLE_DESC { Count: samples, Quality: 0 },
                BindFlags: bind.0 as u32,
                ..Default::default()
            };
            let color = texture(gpu, &flat(COLOR, 4, D3D11_BIND_RENDER_TARGET))?;
            let depth_texture = texture(gpu, &flat(DXGI_FORMAT_D32_FLOAT, 4, D3D11_BIND_DEPTH_STENCIL))?;
            let (mut color_view, mut depth_view) = (None, None);
            d.CreateRenderTargetView(&color, None, Some(&mut color_view))?;
            d.CreateDepthStencilView(&depth_texture, None, Some(&mut depth_view))?;

            Ok(Scene {
                vertices: gpu.filled(&model.vertices, D3D11_BIND_VERTEX_BUFFER)?,
                indices: gpu.filled(&model.indices, D3D11_BIND_INDEX_BUFFER)?,
                model,
                style,
                ink,
                screen,
                frame: gpu.constants::<Frame>(D3D11_BIND_CONSTANT_BUFFER)?,
                draw: gpu.constants::<Draw>(D3D11_BIND_CONSTANT_BUFFER)?,
                vs_model: given(vs_model)?,
                ps_model: given(ps_model)?,
                vs_depth: given(vs_depth)?,
                vs_ground: given(vs_ground)?,
                ps_ground: given(ps_ground)?,
                layout: given(layout)?,
                studio: studio_cube(gpu, &light)?,
                diffuse: light.diffuse,
                shadow_view: given(shadow_view)?,
                shadow_map: given(shadow_map)?,
                samplers,
                raster: raster(D3D11_CULL_BACK)?,
                both_sides: raster(D3D11_CULL_NONE)?,
                solid: gpu.blend(false)?,
                over: gpu.blend(true)?,
                depth_write: depth(D3D11_DEPTH_WRITE_MASK_ALL)?,
                depth_read: depth(D3D11_DEPTH_WRITE_MASK_ZERO)?,
                target: Target { color, color_view: given(color_view)?, depth_view: given(depth_view)?, size },
                picture: texture(gpu, &flat(COLOR, 1, D3D11_BIND_SHADER_RESOURCE))?,
            })
        }
    }

    pub fn render(&self, gpu: &Gpu, shot: Shot) -> Result<()> {
        let screen = self.screen.as_ref().map(|s| s.show(gpu, shot.time)).transpose()?;
        let (m, t) = (&self.model, shot.time);
        let arrived = if shot.still { 1.0 } else { ease_out(t / 1.15) };
        let calm = if shot.still { 0.0 } else { unit(t - 1.6) };
        let lift = (t * 1.25).sin() * 0.02 * calm + (1.0 - arrived) * 0.1;
        let turn = m.rest + (t * 0.62).sin() * 0.17 * calm - (1.0 - arrived) * 2.1 + shot.spin;
        let size = 0.92 + 0.08 * arrived;
        let root = Mat4::translation(0.0, lift, 0.0) * Mat4::rotation(m.tilt, turn, 0.0) * Mat4::scaling(size, size, size);
        let nodes = m.pose(t);

        let [w, h] = self.target.size.map(|v| v as f32);
        let aspect = w / h;
        let view = Mat4::look_at(EYE, [0.0, -0.04, 0.0]);
        let light = Mat4::orthographic(2.6, 0.5, 14.0) * Mat4::look_at(KEY_LIGHT, [0.0; 3]);
        gpu.update(
            &self.frame,
            &Frame {
                view_proj: Mat4::perspective(22.0 / aspect.min(1.0), aspect, 0.1, 40.0) * view,
                light_view_proj: light,
                eye: EYE,
                exposure: if self.style == ModelStyle::Clay { 0.95 } else { 1.02 },
                key_dir: normalize(KEY_LIGHT),
                key_power: match self.style {
                    ModelStyle::Clay => 2.1,
                    ModelStyle::Retro => 2.5,
                    ModelStyle::Premium | ModelStyle::Hologram => 1.5,
                },
                diffuse: self.diffuse.map(|c| [c[0], c[1], c[2], 0.0]),
                time: t,
                snap: if self.style == ModelStyle::Retro { 110.0 } else { 0.0 },
                ink: self.ink as u32 as f32,
                unused: 0.0,
            },
        );
        let whole = |w, h| D3D11_VIEWPORT { Width: w, Height: h, MaxDepth: 1.0, ..Default::default() };
        let c = &gpu.context;
        // SAFETY: every object bound here belongs to this device and lives as long as `self`; the draws stay inside the index buffer
        // because the batches were counted while it was filled.
        unsafe {
            let hologram = self.style == ModelStyle::Hologram;
            let light = linear(m.finish.light);
            // Which batches: solid ones, see-through ones, those that give a shadow.
            let batches = |wanted: &dyn Fn(&Batch) -> bool| {
                for b in m.batches.iter().filter(|b| wanted(b)) {
                    let node = nodes[b.node];
                    if !node.visible {
                        continue;
                    }
                    let world = root * node.at;
                    let k = b.material;
                    let power = if k.glow && !hologram { node.power } else { 1.0 };
                    let [r, g, bl] = if hologram { light } else { k.color.map(|v| v * power) };
                    let (kind, across, along) = match k.pattern {
                        Pattern::None => (0.0, 0.0, 0.0),
                        Pattern::Weave(x, y) => (1.0, x, y),
                        Pattern::Grille(x, y) => (2.0, x, y),
                    };
                    gpu.update(
                        &self.draw,
                        &Draw {
                            world,
                            normal_world: world.for_normals(),
                            color: [r, g, bl, node.opacity],
                            material: [k.roughness, k.metal, k.coat, k.coat_roughness],
                            flags: [k.glow, k.screen, k.keys, k.shiny].map(|f| f as u32 as f32),
                            pattern: [kind, across, along, k.mirror],
                        },
                    );
                    let count = b.indices.end - b.indices.start;
                    let count = if node.drawn < 1.0 { (count as f32 * node.drawn) as u32 / 3 * 3 } else { count };
                    c.DrawIndexed(count, b.indices.start, 0);
                }
            };
            c.ClearState();
            c.IASetInputLayout(&self.layout);
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.IASetVertexBuffers(0, 1, Some(&Some(self.vertices.clone())), Some(&(size_of::<Vertex>() as u32)), Some(&0));
            c.IASetIndexBuffer(&self.indices, DXGI_FORMAT_R32_UINT, 0);
            let constants = [Some(self.frame.clone()), Some(self.draw.clone())];
            c.VSSetConstantBuffers(0, Some(&constants));
            c.PSSetConstantBuffers(0, Some(&constants));
            c.RSSetState(&self.raster);

            // The key light's shadow.
            c.OMSetDepthStencilState(&self.depth_write, 0);
            c.OMSetRenderTargets(None, &self.shadow_view);
            c.ClearDepthStencilView(&self.shadow_view, D3D11_CLEAR_DEPTH.0, 1.0, 0);
            c.RSSetViewports(Some(&[whole(SHADOW_SIZE as f32, SHADOW_SIZE as f32)]));
            c.VSSetShader(&self.vs_depth, None);
            if matches!(self.style, ModelStyle::Premium | ModelStyle::Clay) {
                batches(&|b| !b.see_through && !b.material.glow);
            }

            // The device.
            c.OMSetRenderTargets(Some(&[Some(self.target.color_view.clone())]), &self.target.depth_view);
            c.ClearRenderTargetView(&self.target.color_view, &[0.0; 4]);
            c.ClearDepthStencilView(&self.target.depth_view, D3D11_CLEAR_DEPTH.0, 1.0, 0);
            c.RSSetViewports(Some(&[whole(w, h)]));
            c.PSSetShaderResources(0, Some(&[Some(self.studio.clone()), Some(self.shadow_map.clone()), screen]));
            c.PSSetSamplers(0, Some(&self.samplers));
            c.VSSetShader(&self.vs_model, None);
            c.PSSetShader(&self.ps_model, None);
            c.OMSetBlendState(&self.solid, None, u32::MAX);
            batches(&|b| !b.see_through && (!hologram || b.material.glow));

            // The soft spot under it, then what can be seen through.
            c.OMSetBlendState(&self.over, None, u32::MAX);
            c.OMSetDepthStencilState(&self.depth_read, 0);
            let wide = m.span * 1.12 * size;
            let world = Mat4::translation(0.0, m.foot - 0.1, 0.0) * Mat4::scaling(wide, 1.0, (wide * 0.6).min(1.5));
            let opacity = unit(t / 0.5) * (1.0 - lift * 2.0) * 0.9;
            gpu.update(&self.draw, &Draw { world, normal_world: world, color: [0.0, 0.0, 0.0, opacity], material: [0.0; 4], flags: [0.0; 4], pattern: [0.0; 4] });
            c.VSSetShader(&self.vs_ground, None);
            c.PSSetShader(&self.ps_ground, None);
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            c.RSSetState(None);
            if !hologram {
                c.Draw(4, 0);
            }
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.RSSetState(&self.raster);
            c.VSSetShader(&self.vs_model, None);
            c.PSSetShader(&self.ps_model, None);
            if hologram {
                c.RSSetState(&self.both_sides);
                batches(&|b| !b.see_through && !b.material.glow);
            }
            batches(&|b| b.see_through);

            c.OMSetRenderTargets(None, None);
            c.ResolveSubresource(&self.picture, 0, &self.target.color, 0, COLOR);
        }
        Ok(())
    }
}

/// The studio's light as a cube texture in half floats.
fn studio_cube(gpu: &Gpu, light: &studio::Studio) -> Result<ID3D11ShaderResourceView> {
    let levels: Vec<Vec<[u16; 4]>> = light.levels.iter().map(|l| l.iter().map(|c| [half(c[0]), half(c[1]), half(c[2]), half(1.0)]).collect()).collect();
    let mut parts = Vec::with_capacity(6 * studio::LEVELS);
    for face in 0..6 {
        for (i, level) in levels.iter().enumerate() {
            let size = studio::SIZE >> i;
            parts.push(D3D11_SUBRESOURCE_DATA { pSysMem: level[face * size * size..].as_ptr().cast(), SysMemPitch: (size * 8) as u32, SysMemSlicePitch: 0 });
        }
    }
    let desc = D3D11_TEXTURE2D_DESC {
        Width: studio::SIZE as u32,
        Height: studio::SIZE as u32,
        MipLevels: studio::LEVELS as u32,
        ArraySize: 6,
        Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_IMMUTABLE,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        MiscFlags: D3D11_RESOURCE_MISC_TEXTURECUBE.0 as u32,
        ..Default::default()
    };
    let (mut cube, mut view) = (None, None);
    // SAFETY: there is one part for each face and level, each with as many rows as its level has; `levels` outlives the call.
    unsafe {
        gpu.device.CreateTexture2D(&desc, Some(parts.as_ptr()), Some(&mut cube))?;
        gpu.device.CreateShaderResourceView(&given(cube)?, None, Some(&mut view))?;
    }
    given(view)
}

/// A half float, for the small positive values that light has.
fn half(v: f32) -> u16 {
    let bits = v.clamp(0.0, 60000.0).to_bits();
    let exponent = (bits >> 23) as i32 - 112;
    if exponent <= 0 { 0 } else { ((exponent as u32) << 10 | (bits >> 13 & 0x3ff)) as u16 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_floats() {
        assert_eq!([0.0, 1.0, 0.5, 2.0, 5.5].map(half), [0, 0x3c00, 0x3800, 0x4000, 0x4580]);
    }

    #[test]
    fn constant_buffers_have_the_shaders_layout() {
        assert_eq!((size_of::<Frame>(), size_of::<Draw>()), (64 * 2 + 32 + 144 + 16, 64 * 2 + 64));
    }
}
