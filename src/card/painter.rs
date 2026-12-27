//! Draws the whole card into a texture: its body and shadow, the device, the text and the level.

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, ID2D1Bitmap1, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D11::{D3D11_BIND_CONSTANT_BUFFER, D3D11_VIEWPORT, ID3D11Buffer, ID3D11PixelShader, ID3D11RenderTargetView, ID3D11Texture2D, ID3D11VertexShader};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
    DWRITE_WORD_WRAPPING_NO_WRAP, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_UNKNOWN;
use windows::Win32::Graphics::Dxgi::IDXGISurface;
use windows::core::{HSTRING, Interface, Result, w};

use super::gpu::{Gpu, given};
use super::models::Kind;
use super::scene::{Scene, Shot};
use super::{Area, Content, Layout, MARGIN, Skin};
use crate::look::Color;

/// Used when the font of the look is not on this PC.
const FALLBACK_FONT: &str = "Segoe UI";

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

fn straight(c: Color) -> [f32; 4] {
    [c.r, c.g, c.b, c.a].map(|v| v as f32 / 255.0)
}

/// What a card looks like: everything the painter needs besides the moment.
pub struct Card<'a> {
    pub kind: Kind,
    pub content: &'a Content,
    pub layout: Layout,
    pub skin: Skin,
    pub font: &'a str,
    /// Pixels per logical pixel.
    pub scale: f32,
}

pub struct Painter {
    scene: Scene,
    picture: ID2D1Bitmap1,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    constants: ID3D11Buffer,
    body: Body,
    layout: Layout,
    skin: Skin,
    scale: f32,
    title: (HSTRING, IDWriteTextFormat),
    state: (HSTRING, IDWriteTextFormat),
    level: Option<(HSTRING, IDWriteTextFormat, f32, bool)>,
    brush: ID2D1SolidColorBrush,
}

/// A texture as something Direct2D draws from or on.
fn bitmap(gpu: &Gpu, texture: &ID3D11Texture2D, scale: f32, target: bool) -> Result<ID2D1Bitmap1> {
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_UNKNOWN, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
        dpiX: 96.0 * scale,
        dpiY: 96.0 * scale,
        bitmapOptions: if target { D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW } else { D2D1_BITMAP_OPTIONS_NONE },
        ..Default::default()
    };
    // SAFETY: the texture is of the device Direct2D was made for; the bitmap keeps it alive.
    unsafe { gpu.d2d.CreateBitmapFromDxgiSurface(&texture.cast::<IDXGISurface>()?, Some(&props)) }
}

fn text_format(gpu: &Gpu, font: &str, weight: DWRITE_FONT_WEIGHT, size: f32, centered: bool) -> Result<IDWriteTextFormat> {
    // SAFETY: calls on live objects; the strings outlive them.
    unsafe {
        let mut fonts = None;
        gpu.dwrite.GetSystemFontCollection(&mut fonts, false)?;
        let (mut index, mut found) = (0, false.into());
        given(fonts)?.FindFamilyName(&HSTRING::from(font), &mut index, &mut found)?;
        let font = if found.as_bool() { font } else { FALLBACK_FONT };
        let f = gpu.dwrite.CreateTextFormat(&HSTRING::from(font), None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!(""))?;
        f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        f.SetTextAlignment(if centered { DWRITE_TEXT_ALIGNMENT_CENTER } else { DWRITE_TEXT_ALIGNMENT_LEADING })?;
        // A long name ends in dots.
        let dots = gpu.dwrite.CreateEllipsisTrimmingSign(&f)?;
        f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &dots)?;
        Ok(f)
    }
}

impl Painter {
    pub fn new(gpu: &Gpu, card: &Card) -> Result<Painter> {
        let l = card.layout;
        let px = |v: f32| (v * card.scale).round();
        let scene = Scene::new(gpu, card.kind, [px(l.model[2]) as u32, px(l.model[3]) as u32])?;
        let format = |weight, size| text_format(gpu, card.font, weight, size, l.centered);
        let level = match &card.content.level {
            Some(v) => Some((HSTRING::from(&v.text), format(DWRITE_FONT_WEIGHT_SEMI_BOLD, l.level_font)?, v.filled.clamp(0.0, 1.0), v.low)),
            None => None,
        };
        let (mut vs, mut ps) = (None, None);
        // SAFETY: the bytecode was made by build.rs for these stages.
        let brush = unsafe {
            gpu.device.CreateVertexShader(include_bytes!(concat!(env!("OUT_DIR"), "/vs_card.cso")), None, Some(&mut vs))?;
            gpu.device.CreatePixelShader(include_bytes!(concat!(env!("OUT_DIR"), "/ps_card.cso")), None, Some(&mut ps))?;
            gpu.d2d.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?
        };
        Ok(Painter {
            picture: bitmap(gpu, &scene.picture, card.scale, false)?,
            scene,
            vs: given(vs)?,
            ps: given(ps)?,
            constants: gpu.constants::<Body>(D3D11_BIND_CONSTANT_BUFFER)?,
            body: Body {
                rect: [px(MARGIN[0]), px(MARGIN[1]), px(l.size[0]), px(l.size[1])],
                fill: straight(card.skin.fill),
                edge: straight(card.skin.edge),
                radius: l.radius * card.scale,
                scale: card.scale,
                shadows: card.skin.shadows,
            },
            layout: l,
            skin: card.skin,
            scale: card.scale,
            title: (HSTRING::from(&card.content.title), format(DWRITE_FONT_WEIGHT_SEMI_BOLD, l.title_font)?),
            state: (HSTRING::from(&card.content.state), format(DWRITE_FONT_WEIGHT_MEDIUM, l.state_font)?),
            level,
            brush,
        })
    }

    /// Draws one moment. `target` has the size of the layout's window.
    pub fn paint(&self, gpu: &Gpu, target: &ID3D11Texture2D, size: [u32; 2], shot: Shot) -> Result<()> {
        self.scene.render(gpu, shot);
        gpu.update(&self.constants, &self.body);
        let (c, d) = (&gpu.context, &gpu.d2d);
        let l = &self.layout;
        // SAFETY: everything bound or drawn belongs to `gpu` and outlives the calls; the target is let go before it is presented.
        unsafe {
            let mut view: Option<ID3D11RenderTargetView> = None;
            gpu.device.CreateRenderTargetView(target, None, Some(&mut view))?;
            c.ClearState();
            c.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: size[0] as f32, Height: size[1] as f32, MaxDepth: 1.0, ..Default::default() }]));
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.OMSetRenderTargets(Some(&[view]), None);
            c.VSSetShader(&self.vs, None);
            c.PSSetShader(&self.ps, None);
            c.PSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));
            c.Draw(3, 0);
            c.OMSetRenderTargets(None, None);

            let surface = bitmap(gpu, target, self.scale, true)?;
            d.SetDpi(96.0 * self.scale, 96.0 * self.scale);
            d.SetTarget(&surface);
            d.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            d.BeginDraw();
            let origin = [self.body.rect[0] / self.scale, self.body.rect[1] / self.scale];
            let rect = |a: Area| D2D_RECT_F { left: origin[0] + a[0], top: origin[1] + a[1], right: origin[0] + a[0] + a[2], bottom: origin[1] + a[1] + a[3] };
            // Whole pixels, so that the picture is not blurred.
            let snap = |v: f32| (v * self.scale).round() / self.scale;
            let m = rect(l.model);
            let (x, y, p) = (snap(m.left), snap(m.top), self.picture.GetSize());
            let place = D2D_RECT_F { left: x, top: y, right: x + p.width, bottom: y + p.height };
            d.DrawBitmap(&self.picture, Some(&place), 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None);

            let ink = |color: Color, opacity: f32| {
                let [r, g, b, a] = straight(color);
                self.brush.SetColor(&D2D1_COLOR_F { r, g, b, a: a * opacity });
            };
            let text = |t: &(HSTRING, IDWriteTextFormat), a: Area| d.DrawText(&t.0, &t.1, &rect(a), &self.brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
            ink(self.skin.text, 1.0);
            text(&self.title, l.title);
            ink(self.skin.text, 0.72);
            text(&self.state, l.state);
            if let Some((words, format, filled, low)) = &self.level {
                ink(self.skin.text, 1.0);
                text(&(words.clone(), format.clone()), l.level);
                let bar = |width: f32| {
                    let r = l.bar[3] / 2.0;
                    D2D1_ROUNDED_RECT { rect: rect([l.bar[0], l.bar[1], width, l.bar[3]]), radiusX: r, radiusY: r }
                };
                ink(self.skin.text, 0.16);
                d.FillRoundedRectangle(&bar(l.bar[2]), &self.brush);
                if *filled > 0.0 {
                    ink(if *low { self.skin.danger } else { self.skin.level }, 1.0);
                    d.FillRoundedRectangle(&bar((l.bar[2] * filled).max(l.bar[3])), &self.brush);
                }
            }
            let done = d.EndDraw(None, None);
            d.SetTarget(None);
            done
        }
    }

    /// The card's rectangle inside the window, in pixels.
    pub fn card_rect(&self) -> RECT {
        let [x, y, w, h] = self.body.rect.map(|v| v as i32);
        RECT { left: x, top: y, right: x + w, bottom: y + h }
    }
}
