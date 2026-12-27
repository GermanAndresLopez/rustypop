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
use super::models::{Kind, Model};
use super::studio;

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
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Draw {
    world: Mat4,
    normal_world: Mat4,
    color: [f32; 4],
    material: [f32; 4],
    flags: [f32; 4],
}

/// The moment to draw.
#[derive(Clone, Copy, Debug)]
pub struct Shot {
    /// The model's second.
    pub time: f32,
    /// Shows it at rest: no turning in, no swaying.
    pub still: bool,
}

struct Target {
    color: ID3D11Texture2D,
    color_view: ID3D11RenderTargetView,
    depth_view: ID3D11DepthStencilView,
    size: [u32; 2],
}

pub struct Scene {
    model: Model,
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
    pub fn new(gpu: &Gpu, kind: Kind, size: [u32; 2]) -> Result<Scene> {
        let model = Model::new(kind);
        let light = studio::build();
        let d = &gpu.device;
        // SAFETY: creation calls on a live device. The bytecode was made by build.rs for these stages; every description and
        // out-pointer lives until its call returns.
        unsafe {
            let (mut vs_model, mut ps_model, mut vs_depth, mut vs_ground, mut ps_ground, mut layout) = (None, None, None, None, None, None);
            d.CreateVertexShader(shader!("vs_model"), None, Some(&mut vs_model))?;
            d.CreatePixelShader(shader!("ps_model"), None, Some(&mut ps_model))?;
            d.CreateVertexShader(shader!("vs_depth"), None, Some(&mut vs_depth))?;
            d.CreateVertexShader(shader!("vs_ground"), None, Some(&mut vs_ground))?;
            d.CreatePixelShader(shader!("ps_ground"), None, Some(&mut ps_ground))?;
            let element = |name, offset| D3D11_INPUT_ELEMENT_DESC {
                SemanticName: name,
                Format: DXGI_FORMAT_R32G32B32_FLOAT,
                AlignedByteOffset: offset,
                InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
                ..Default::default()
            };
            d.CreateInputLayout(&[element(s!("POSITION"), 0), element(s!("NORMAL"), 12)], shader!("vs_model"), Some(&mut layout))?;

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
            let mut raster = None;
            let desc = D3D11_RASTERIZER_DESC {
                FillMode: D3D11_FILL_SOLID,
                CullMode: D3D11_CULL_BACK,
                FrontCounterClockwise: true.into(),
                DepthClipEnable: true.into(),
                MultisampleEnable: true.into(),
                ..Default::default()
            };
            d.CreateRasterizerState(&desc, Some(&mut raster))?;
            let blend = |on: bool| {
                let mut desc = D3D11_BLEND_DESC::default();
                desc.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                    BlendEnable: on.into(),
                    SrcBlend: D3D11_BLEND_ONE,
                    DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                    BlendOp: D3D11_BLEND_OP_ADD,
                    SrcBlendAlpha: D3D11_BLEND_ONE,
                    DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                    BlendOpAlpha: D3D11_BLEND_OP_ADD,
                    RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
                };
                let mut out = None;
                d.CreateBlendState(&desc, Some(&mut out))?;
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
                raster: given(raster)?,
                solid: blend(false)?,
                over: blend(true)?,
                depth_write: depth(D3D11_DEPTH_WRITE_MASK_ALL)?,
                depth_read: depth(D3D11_DEPTH_WRITE_MASK_ZERO)?,
                target: Target { color, color_view: given(color_view)?, depth_view: given(depth_view)?, size },
                picture: texture(gpu, &flat(COLOR, 1, D3D11_BIND_SHADER_RESOURCE))?,
            })
        }
    }

    pub fn render(&self, gpu: &Gpu, shot: Shot) {
        let (m, t) = (&self.model, shot.time);
        let arrived = if shot.still { 1.0 } else { ease_out(t / 1.15) };
        let calm = if shot.still { 0.0 } else { unit(t - 1.6) };
        let lift = (t * 1.25).sin() * 0.02 * calm + (1.0 - arrived) * 0.1;
        let turn = m.rest + (t * 0.62).sin() * 0.17 * calm - (1.0 - arrived) * 2.1;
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
                exposure: 1.02,
                key_dir: normalize(KEY_LIGHT),
                key_power: 1.5,
                diffuse: self.diffuse.map(|c| [c[0], c[1], c[2], 0.0]),
            },
        );
        let whole = |w, h| D3D11_VIEWPORT { Width: w, Height: h, MaxDepth: 1.0, ..Default::default() };
        let c = &gpu.context;
        // SAFETY: every object bound here belongs to this device and lives as long as `self`; the draws stay inside the index buffer
        // because the batches were counted while it was filled.
        unsafe {
            let batches = |see_through: bool, solid_only: bool| {
                for b in m.batches.iter().filter(|b| b.see_through == see_through && !(solid_only && b.material.glow)) {
                    let node = nodes[b.node];
                    if !node.visible {
                        continue;
                    }
                    let world = root * node.at;
                    let [r, g, bl] = b.material.color;
                    let k = b.material;
                    gpu.update(
                        &self.draw,
                        &Draw {
                            world,
                            normal_world: world.for_normals(),
                            color: [r, g, bl, node.opacity],
                            material: [k.roughness, k.metal, k.coat, k.coat_roughness],
                            flags: [k.glow as u32 as f32, 0.0, 0.0, 0.0],
                        },
                    );
                    c.DrawIndexed(b.indices.end - b.indices.start, b.indices.start, 0);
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
            batches(false, true);

            // The device.
            c.OMSetRenderTargets(Some(&[Some(self.target.color_view.clone())]), &self.target.depth_view);
            c.ClearRenderTargetView(&self.target.color_view, &[0.0; 4]);
            c.ClearDepthStencilView(&self.target.depth_view, D3D11_CLEAR_DEPTH.0, 1.0, 0);
            c.RSSetViewports(Some(&[whole(w, h)]));
            c.PSSetShaderResources(0, Some(&[Some(self.studio.clone()), Some(self.shadow_map.clone())]));
            c.PSSetSamplers(0, Some(&self.samplers));
            c.VSSetShader(&self.vs_model, None);
            c.PSSetShader(&self.ps_model, None);
            c.OMSetBlendState(&self.solid, None, u32::MAX);
            batches(false, false);

            // The soft spot under it, then what can be seen through.
            c.OMSetBlendState(&self.over, None, u32::MAX);
            c.OMSetDepthStencilState(&self.depth_read, 0);
            let wide = m.span * 1.12 * size;
            let world = Mat4::translation(0.0, m.foot - 0.1, 0.0) * Mat4::scaling(wide, 1.0, (wide * 0.6).min(1.5));
            let opacity = unit(t / 0.5) * (1.0 - lift * 2.0) * 0.9;
            gpu.update(&self.draw, &Draw { world, normal_world: world, color: [0.0, 0.0, 0.0, opacity], material: [0.0; 4], flags: [0.0; 4] });
            c.VSSetShader(&self.vs_ground, None);
            c.PSSetShader(&self.ps_ground, None);
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            c.RSSetState(None);
            c.Draw(4, 0);
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.RSSetState(&self.raster);
            c.VSSetShader(&self.vs_model, None);
            c.PSSetShader(&self.ps_model, None);
            batches(true, false);

            c.OMSetRenderTargets(None, None);
            c.ResolveSubresource(&self.picture, 0, &self.target.color, 0, COLOR);
        }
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
        assert_eq!((size_of::<Frame>(), size_of::<Draw>()), (64 * 2 + 32 + 144, 64 * 2 + 48));
    }
}
