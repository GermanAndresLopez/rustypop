//! The card in the settings: the real one, drawn into the window. It moves when something was changed and then stands still.

use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D1_GRADIENT_STOP};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_ROUNDED_RECT, ID2D1Bitmap1, ID2D1RenderTarget,
};
use windows::Win32::Graphics::Direct3D11::{D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_TEXTURE2D_DESC, ID3D11Texture2D};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::core::{Interface, Result};
use windows_numerics::Vector2;

use super::ui::{Ui, id, rect};
use crate::card::anim::{FINAL, model_time};
use crate::card::gpu::{Gpu, bitmap, given};
use crate::card::models::Kind;
use crate::card::painter::{Card, Painter};
use crate::card::scene::Shot;
use crate::card::{Area, Content, Layout, Skin};
use crate::config::{CardSize, CardStyle, ModelStyle, Tone};
use crate::look::Look;

/// All that decides how the card looks.
#[derive(Clone, PartialEq)]
pub struct Spec {
    pub kind: Kind,
    pub model_style: ModelStyle,
    pub tone: Option<Tone>,
    pub card_style: CardStyle,
    pub size: CardSize,
    pub content: Content,
}

struct Made {
    spec: Spec,
    pixels_per_unit: f32,
    painter: Painter,
    texture: ID3D11Texture2D,
    picture: ID2D1Bitmap1,
    part: f32,
    /// The card with the room around it.
    size: [f32; 2],
}

#[derive(Default)]
pub struct Preview {
    made: Option<Made>,
    clock: f32,
    pub playing: bool,
    /// The card's size for which it is drawn sharp.
    pub percent: u32,
}

/// The size on the screen cannot be shown in here, but whether it grows or shrinks can.
fn part(percent: u32) -> f32 {
    0.72 + 0.28 * (percent.max(70) as f32 - 70.0) / 90.0
}

/// Seconds after which nothing moves any more.
const END: f32 = 11.0;

impl Preview {
    /// From the beginning.
    pub fn play(&mut self) {
        (self.clock, self.playing) = (0.0, true);
    }

    /// Another look: everything is made again.
    pub fn forget(&mut self) {
        self.made = None;
    }

    /// Draws the card's next moment into its texture. Outside of `BeginDraw`.
    pub fn step(&mut self, gpu: &Gpu, spec: Spec, look: &Look, (stage, scale): (Area, f32), dt: f32, still: bool) -> Result<()> {
        let layout = Layout::new(spec.size, spec.content.level.is_some(), look.text_percent as f32 / 100.0);
        let fit = ((stage[3] - 26.0) / layout.size[1]).min((stage[2] - 130.0) / layout.size[0]).min(1.5) * scale * part(self.percent);
        if self.made.as_ref().is_none_or(|m| m.spec != spec || m.pixels_per_unit != fit) {
            let skin = Skin::new(spec.card_style, look);
            let card = Card { kind: spec.kind, model_style: spec.model_style, tone: spec.tone, content: &spec.content, layout, skin, font: &look.font, scale: fit };
            let painter = Painter::new(gpu, &card)?;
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
            let mut texture = None;
            // SAFETY: only the description is read.
            unsafe { gpu.device.CreateTexture2D(&desc, None, Some(&mut texture))? };
            let texture = given(texture)?;
            let picture = bitmap(gpu, &texture, 1.0, false)?;
            self.made = Some(Made { spec, pixels_per_unit: fit, painter, texture, picture, part: part(self.percent), size: size.map(|v| v as f32 / scale) });
            if !self.playing {
                self.clock = END;
            }
            self.draw_card(gpu, still)?;
        } else if self.playing {
            self.clock += dt;
            self.draw_card(gpu, still)?;
        }
        if self.clock >= END || still {
            self.playing = false;
        }
        Ok(())
    }

    fn draw_card(&self, gpu: &Gpu, still: bool) -> Result<()> {
        let Some(m) = &self.made else { return Ok(()) };
        let time = if still { FINAL } else { model_time(self.clock) };
        m.painter.paint(gpu, &m.texture, Shot { time, still, spin: 0.0 })
    }

    /// Puts it on its stage. `percent` is the card's size in the settings. With `only_card` the stage's edges stay as they are.
    pub fn show(&self, ui: &mut Ui, stage: Area, percent: u32, only_card: bool) -> Result<()> {
        let size = ui.anim(id("preview size"), part(percent), 0.3);
        let d = &ui.gpu.d2d;
        // Away from the edge when only this part is drawn: half a pixel drawn over and over would show there.
        let edge = if only_card { 2.0 } else { 0.0 };
        let middle = [stage[0] + 56.0, stage[1] + edge, stage[2] - 112.0, stage[3] - 2.0 * edge];
        // SAFETY: between BeginDraw and EndDraw, on live objects; the clip is taken back.
        unsafe {
            let color = |v: u32| D2D1_COLOR_F { r: (v >> 16 & 255) as f32 / 255.0, g: (v >> 8 & 255) as f32 / 255.0, b: (v & 255) as f32 / 255.0, a: 1.0 };
            // A quiet wallpaper, on which light, dark and see-through cards can be judged.
            let stops = [(0.0, 0x35588f), (0.55, 0x6a62a8), (1.0, 0xb8769a)].map(|(position, c)| D2D1_GRADIENT_STOP { position, color: color(c) });
            let stops = d.cast::<ID2D1RenderTarget>()?.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let ends = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2 { X: stage[0], Y: stage[1] },
                endPoint: Vector2 { X: stage[0] + stage[2], Y: stage[1] + stage[3] },
            };
            let brush = d.CreateLinearGradientBrush(&ends, None, &stops)?;
            if only_card {
                d.PushAxisAlignedClip(&rect(middle), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            }
            d.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(stage), radiusX: 16.0, radiusY: 16.0 }, &brush);
            if !only_card {
                d.PushAxisAlignedClip(&rect(middle), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            }
            if let Some(m) = &self.made {
                let [w, h] = m.size.map(|v| v * size / m.part);
                // The room above and below the card is not the same: the card stands in the middle, not the picture.
                let r = m.painter.card_rect();
                let unit = w / m.picture.GetPixelSize().width as f32;
                let (cx, cy) = ((r.left + r.right) as f32 / 2.0 * unit, (r.top + r.bottom) as f32 / 2.0 * unit);
                let at = [stage[0] + stage[2] / 2.0 - cx, stage[1] + stage[3] / 2.0 - cy, w, h];
                d.DrawBitmap(&m.picture, Some(&rect(at)), 1.0, D2D1_INTERPOLATION_MODE_LINEAR, None, None);
            }
            d.PopAxisAlignedClip();
        }
        Ok(())
    }
}
