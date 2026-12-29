//! Draws the whole card into a texture. Everything that does not move (body, shadow, text, level) is drawn once and kept; each frame is a
//! copy of it with the device on top.

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F, D2D1_COMPOSITE_MODE_SOURCE_OVER};
use windows::Win32::Graphics::Direct2D::{
    CLSID_D2D1Shadow, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_PROPERTY_TYPE_FLOAT, D2D1_ROUNDED_RECT, D2D1_SHADOW_PROP_BLUR_STANDARD_DEVIATION,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::Direct3D::{D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST, D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_TEXTURE2D_DESC, D3D11_VIEWPORT, ID3D11BlendState, ID3D11Buffer, ID3D11PixelShader,
    ID3D11RenderTargetView, ID3D11ShaderResourceView, ID3D11Texture2D, ID3D11VertexShader,
};
use windows::Win32::Graphics::DirectWrite::{DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL, IDWriteTextFormat};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::core::{HSTRING, Result};
use windows_numerics::Vector2;

use super::gpu::{Gpu, bitmap, given, text_format};
use super::anim::unit;
use super::models::Kind;
use super::scene::{Scene, Shot};
use super::{Area, Content, Layout, MARGIN, Skin};
use crate::config::{ModelStyle, Tone};
use crate::look::Color;

/// The retro style is drawn with no more lines than this and then enlarged.
const RETRO_LINES: u32 = 150;

#[repr(C)]
#[derive(Clone, Copy)]
struct Body {
    rect: [f32; 4],
    fill: [f32; 4],
    edge: [f32; 4],
    radius: f32,
    scale: f32,
    shadows: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Picture {
    place: [f32; 4],
    window: [f32; 2],
    pixel: f32,
    unused: f32,
}

fn straight(c: Color) -> [f32; 4] {
    [c.r, c.g, c.b, c.a].map(|v| v as f32 / 255.0)
}

/// What a card looks like: everything the painter needs besides the moment.
pub struct Card<'a> {
    pub kind: Kind,
    pub model_style: ModelStyle,
    /// Its colours; without them those of its kind.
    pub tone: Option<Tone>,
    pub content: &'a Content,
    pub layout: Layout,
    pub skin: Skin,
    pub font: &'a str,
    /// Pixels per logical pixel.
    pub scale: f32,
}

type Line = (HSTRING, IDWriteTextFormat);
/// The figure, how full the bar is, and whether that is bad.
type LevelLine = Option<(Line, f32, bool)>;

/// What the card says, ready to be drawn.
fn lines(gpu: &Gpu, content: &Content, l: &Layout, font: &str) -> Result<(Line, Line, LevelLine)> {
    let line = |text: &str, weight, size| Ok::<Line, windows::core::Error>((HSTRING::from(text), text_format(gpu, font, weight, size, l.centered)?));
    let level = match &content.level {
        Some(v) => Some((line(&v.text, DWRITE_FONT_WEIGHT_SEMI_BOLD, l.level_font)?, v.filled.clamp(0.0, 1.0), v.low)),
        None => None,
    };
    Ok((line(&content.title, DWRITE_FONT_WEIGHT_SEMI_BOLD, l.title_font)?, line(&content.state, DWRITE_FONT_WEIGHT_MEDIUM, l.state_font)?, level))
}

pub struct Painter {
    scene: Scene,
    picture: ID3D11ShaderResourceView,
    /// The card without the device.
    still: ID3D11Texture2D,
    size: [u32; 2],
    vs_body: ID3D11VertexShader,
    ps_body: ID3D11PixelShader,
    vs_picture: ID3D11VertexShader,
    ps_picture: ID3D11PixelShader,
    over: ID3D11BlendState,
    body: ID3D11Buffer,
    placed: ID3D11Buffer,
    rect: [f32; 4],
    layout: Layout,
    skin: Skin,
    scale: f32,
    title: Line,
    state: Line,
    level: LevelLine,
    brush: ID2D1SolidColorBrush,
}

macro_rules! shader {
    ($name:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/", $name, ".cso"))
    };
}

impl Painter {
    pub fn new(gpu: &Gpu, card: &Card) -> Result<Painter> {
        let l = card.layout;
        let px = |v: f32| (v * card.scale).round();
        let rect = [px(MARGIN[0]), px(MARGIN[1]), px(l.size[0]), px(l.size[1])];
        // Whole pixels of the retro style, each as large as `pixel` of the screen's.
        let view = [px(l.model[2]) as u32, px(l.model[3]) as u32];
        let pixel = if card.model_style == ModelStyle::Retro { view[1].div_ceil(RETRO_LINES) } else { 1 };
        let scene = Scene::new(gpu, card.kind, card.model_style, card.tone, card.skin.ink, view.map(|v| v / pixel))?;
        let size = card.window_size();
        let desc = D3D11_TEXTURE2D_DESC {
            Width: size[0],
            Height: size[1],
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            ..Default::default()
        };
        let (mut vs_body, mut ps_body, mut vs_picture, mut ps_picture, mut still, mut picture) = (None, None, None, None, None, None);
        let d = &gpu.device;
        // SAFETY: the bytecode was made by build.rs for these stages; the descriptions outlive their calls.
        let brush = unsafe {
            d.CreateVertexShader(shader!("vs_card"), None, Some(&mut vs_body))?;
            d.CreatePixelShader(shader!("ps_card"), None, Some(&mut ps_body))?;
            d.CreateVertexShader(shader!("vs_picture"), None, Some(&mut vs_picture))?;
            d.CreatePixelShader(shader!("ps_picture"), None, Some(&mut ps_picture))?;
            d.CreateTexture2D(&desc, None, Some(&mut still))?;
            d.CreateShaderResourceView(&scene.picture, None, Some(&mut picture))?;
            gpu.d2d.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?
        };
        let place = [rect[0] + px(l.model[0]), rect[1] + px(l.model[1]), (view[0] / pixel * pixel) as f32, (view[1] / pixel * pixel) as f32];
        let (title, state, level) = lines(gpu, card.content, &l, card.font)?;
        let painter = Painter {
            over: gpu.blend(true)?,
            scene,
            picture: given(picture)?,
            still: given(still)?,
            size,
            vs_body: given(vs_body)?,
            ps_body: given(ps_body)?,
            vs_picture: given(vs_picture)?,
            ps_picture: given(ps_picture)?,
            body: gpu.constants::<Body>(D3D11_BIND_CONSTANT_BUFFER)?,
            placed: gpu.filled(&[Picture { place, window: size.map(|v| v as f32), pixel: pixel as f32, unused: 0.0 }], D3D11_BIND_CONSTANT_BUFFER)?,
            rect,
            layout: l,
            skin: card.skin,
            scale: card.scale,
            title,
            state,
            level,
            brush,
        };
        painter.prepare(gpu, 0.0, 1.0)?;
        Ok(painter)
    }

    /// The glass behind the card cannot be had: from now on the card has its own background.
    pub fn without_glass(&mut self, gpu: &Gpu) -> Result<()> {
        self.skin = self.skin.without_glass();
        self.prepare(gpu, 0.0, 1.0)
    }

    /// Other words on a card of the same size.
    pub fn say(&mut self, gpu: &Gpu, content: &Content, layout: Layout, font: &str) -> Result<()> {
        (self.title, self.state, self.level) = lines(gpu, content, &layout, font)?;
        self.layout = layout;
        Ok(())
    }

    /// Draws all that stays the same from frame to frame. `close`: how much of the close button is seen; `grown`: how much of the level.
    pub fn prepare(&self, gpu: &Gpu, close: f32, grown: f32) -> Result<()> {
        let s = &self.skin;
        let body = Body { rect: self.rect, fill: straight(s.fill), edge: straight(s.edge), radius: self.layout.radius * self.scale, scale: self.scale, shadows: s.shadows };
        gpu.update(&self.body, &body);
        let (c, d) = (&gpu.context, &gpu.d2d);
        // SAFETY: everything bound or drawn belongs to `gpu` and outlives the calls; the target is let go at the end.
        unsafe {
            let mut view: Option<ID3D11RenderTargetView> = None;
            gpu.device.CreateRenderTargetView(&self.still, None, Some(&mut view))?;
            let view = given(view)?;
            c.ClearState();
            c.ClearRenderTargetView(&view, &[0.0; 4]);
            if s.body {
                c.RSSetViewports(Some(&[self.viewport()]));
                c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                c.OMSetRenderTargets(Some(&[Some(view)]), None);
                c.VSSetShader(&self.vs_body, None);
                c.PSSetShader(&self.ps_body, None);
                c.PSSetConstantBuffers(0, Some(&[Some(self.body.clone())]));
                c.Draw(3, 0);
                c.OMSetRenderTargets(None, None);
            }

            d.SetDpi(96.0 * self.scale, 96.0 * self.scale);
            d.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let target = bitmap(gpu, &self.still, self.scale, true)?;
            let done = if s.body {
                d.SetTarget(&target);
                d.BeginDraw();
                self.words(gpu, close, grown);
                d.EndDraw(None, None)
            } else {
                // Without a background the text brings its own soft shadow, to be read on any wallpaper.
                let words = d.CreateCommandList()?;
                d.SetTarget(&words);
                d.BeginDraw();
                self.words(gpu, close, grown);
                d.EndDraw(None, None)?;
                words.Close()?;
                let shadow = d.CreateEffect(&CLSID_D2D1Shadow)?;
                shadow.SetInput(0, &words, true);
                shadow.SetValue(D2D1_SHADOW_PROP_BLUR_STANDARD_DEVIATION.0 as u32, D2D1_PROPERTY_TYPE_FLOAT, &2.6f32.to_ne_bytes())?;
                let shadow = shadow.GetOutput()?;
                d.SetTarget(&target);
                d.BeginDraw();
                for dy in [0.0, 1.0] {
                    d.DrawImage(&shadow, Some(&Vector2 { X: 0.0, Y: dy }), None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
                }
                d.DrawImage(&words, None, None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
                d.EndDraw(None, None)
            };
            d.SetTarget(None);
            done
        }
    }

    /// The text, the level and the close button.
    ///
    /// # Safety
    /// Between `BeginDraw` and `EndDraw` of the Direct2D context.
    unsafe fn words(&self, gpu: &Gpu, close: f32, grown: f32) {
        let (d, l, s) = (&gpu.d2d, &self.layout, &self.skin);
        let origin = [self.rect[0] / self.scale, self.rect[1] / self.scale];
        let rect = |a: Area| D2D_RECT_F { left: origin[0] + a[0], top: origin[1] + a[1], right: origin[0] + a[0] + a[2], bottom: origin[1] + a[1] + a[3] };
        // SAFETY: the caller has begun the drawing; everything used belongs to this device.
        unsafe {
            let ink = |color: Color, opacity: f32| {
                let [r, g, b, a] = straight(color);
                self.brush.SetColor(&D2D1_COLOR_F { r, g, b, a: a * opacity });
            };
            let text = |t: &Line, a: Area| d.DrawText(&t.0, &t.1, &rect(a), &self.brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
            ink(s.text, 1.0);
            text(&self.title, l.title);
            ink(s.text, if s.body { 0.72 } else { 0.92 });
            text(&self.state, l.state);
            if let Some((words, filled, low)) = &self.level {
                ink(s.text, unit(grown));
                text(words, l.level);
                let bar = |width: f32| {
                    let r = l.bar[3] / 2.0;
                    D2D1_ROUNDED_RECT { rect: rect([l.bar[0], l.bar[1], width, l.bar[3]]), radiusX: r, radiusY: r }
                };
                ink(s.text, if s.body { 0.16 } else { 0.4 } * unit(grown));
                d.FillRoundedRectangle(&bar(l.bar[2]), &self.brush);
                if *filled * grown > 0.0 {
                    ink(if *low { s.danger } else { s.level }, 1.0);
                    d.FillRoundedRectangle(&bar((l.bar[2] * filled * grown).max(l.bar[3])), &self.brush);
                }
            }
            if close > 0.0 {
                let [x, y, w, _] = l.close;
                let at = |dx: f32, dy: f32| Vector2 { X: origin[0] + x + w / 2.0 + dx, Y: origin[1] + y + w / 2.0 + dy };
                ink(s.text, if s.body { 0.12 } else { 0.35 } * close);
                d.FillEllipse(&D2D1_ELLIPSE { point: at(0.0, 0.0), radiusX: w / 2.0, radiusY: w / 2.0 }, &self.brush);
                ink(s.text, 0.75 * close);
                let k = w * 0.16;
                d.DrawLine(at(-k, -k), at(k, k), &self.brush, 1.6, None);
                d.DrawLine(at(-k, k), at(k, -k), &self.brush, 1.6, None);
            }
        }
    }

    fn viewport(&self) -> D3D11_VIEWPORT {
        D3D11_VIEWPORT { Width: self.size[0] as f32, Height: self.size[1] as f32, MaxDepth: 1.0, ..Default::default() }
    }

    /// Draws one moment. `target` has the size of the layout's window.
    pub fn paint(&self, gpu: &Gpu, target: &ID3D11Texture2D, shot: Shot) -> Result<()> {
        self.scene.render(gpu, shot)?;
        let c = &gpu.context;
        // SAFETY: everything bound or copied belongs to `gpu`; both textures have the same size and format.
        unsafe {
            let mut view: Option<ID3D11RenderTargetView> = None;
            gpu.device.CreateRenderTargetView(target, None, Some(&mut view))?;
            c.ClearState();
            c.CopyResource(target, &self.still);
            c.RSSetViewports(Some(&[self.viewport()]));
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            c.OMSetRenderTargets(Some(&[view]), None);
            c.OMSetBlendState(&self.over, None, u32::MAX);
            c.VSSetShader(&self.vs_picture, None);
            c.PSSetShader(&self.ps_picture, None);
            let placed = [Some(self.placed.clone())];
            c.VSSetConstantBuffers(1, Some(&placed));
            c.PSSetConstantBuffers(1, Some(&placed));
            c.PSSetShaderResources(0, Some(&[Some(self.picture.clone())]));
            c.Draw(4, 0);
            // Nothing stays bound: the picture is drawn into again with the next frame.
            c.ClearState();
        }
        Ok(())
    }

    /// The card's rectangle inside the window, in pixels.
    pub fn card_rect(&self) -> RECT {
        let [x, y, w, h] = self.rect.map(|v| v as i32);
        RECT { left: x, top: y, right: x + w, bottom: y + h }
    }

    pub fn has_glass(&self) -> bool {
        self.skin.glass
    }

    /// The radius of the glass in pixels, and whether it is dark.
    pub fn glass(&self) -> Option<(f32, bool)> {
        self.skin.glass.then_some((self.layout.radius * self.scale, self.skin.dark))
    }
}

impl Card<'_> {
    /// The window's size in pixels.
    pub fn window_size(&self) -> [u32; 2] {
        self.layout.window_size().map(|v| (v * self.scale).ceil() as u32)
    }
}
