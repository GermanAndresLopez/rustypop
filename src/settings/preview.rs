//! The notification in the settings: the real one, with the real glass, on a small desktop. It comes in when something was changed, moves and
//! then stands still.

use windows::Win32::Graphics::Direct2D::{D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_INTERPOLATION_MODE_LINEAR, ID2D1Bitmap1};
use windows::Win32::Graphics::Direct3D11::{D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_TEXTURE2D_DESC, ID3D11Texture2D};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::core::Result;

use super::drawings::{Desk, Screen, glass_picture};
use super::ui::{Ui, id, rect};
use crate::card::anim::{FINAL, model_time, unit};
use crate::card::gpu::{Gpu, bitmap, given};
use crate::card::models::Kind;
use crate::card::painter::{Card, Painter};
use crate::card::place;
use crate::card::scene::Shot;
use crate::card::{Area, Content, Layout, Skin};
use crate::config::{CardSize, CardStyle, ModelStyle, Position, Tone};
use crate::look::{Glass, Look};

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

/// Where the glass is, in pixels of the wallpaper, and how it is.
type GlassKey = ([i32; 4], f32, bool, Glass);

#[derive(Default)]
pub struct Preview {
    made: Option<Made>,
    glass: Option<(GlassKey, Option<ID2D1Bitmap1>)>,
    clock: f32,
    pub playing: bool,
    /// The card's size for which it is drawn sharp.
    pub percent: u32,
    /// Where on the screen the card is, as the user chose it.
    pub place: (Position, [u32; 2]),
}

/// The size on the screen cannot be shown in here, but whether it grows or shrinks can.
fn part(percent: u32) -> f32 {
    0.82 + 0.18 * (percent.max(70) as f32 - 70.0) / 90.0
}

/// Seconds after which nothing moves any more.
const END: f32 = 11.0;
/// The taskbar on the stage, and the room between it and the card.
const BAR: f32 = 34.0;
const GAP: f32 = 16.0;

/// The stage as a screen.
pub fn screen(stage: Area) -> Screen {
    Screen::new(stage, 16.0)
}

/// Where on the stage the buttons for the preview are: across from the card.
pub fn buttons(stage: Area, (position, own): (Position, [u32; 2]), width: f32) -> Area {
    let left = matches!(position, Position::TopLeft | Position::BottomLeft) || position == Position::Custom && own[0] < 400;
    let y = if place::from_top(position, own) { stage[1] + stage[3] - BAR - 12.0 - 36.0 } else { stage[1] + 12.0 };
    [if left { stage[0] + stage[2] - width - 12.0 } else { stage[0] + 12.0 }, y, width, 36.0]
}

/// The card's place on the stage.
fn on_stage(stage: Area, [w, h]: [f32; 2], (position, own): (Position, [u32; 2])) -> Area {
    use Position::*;
    let free = [stage[2] - w - 2.0 * GAP, stage[3] - BAR - h - 2.0 * GAP].map(|v| v.max(0.0));
    let x = match position {
        TopLeft | BottomLeft => 0.0,
        TopCenter | BottomCenter => 0.5,
        TopRight | BottomRight => 1.0,
        Custom => own[0].min(1000) as f32 / 1000.0,
    };
    let y = match position {
        Custom => own[1].min(1000) as f32 / 1000.0,
        _ if place::from_top(position, own) => 0.0,
        _ => 1.0,
    };
    [stage[0] + GAP + free[0] * x, stage[1] + GAP + free[1] * y, w, h]
}

impl Preview {
    /// From the beginning.
    pub fn play(&mut self) {
        (self.clock, self.playing) = (0.0, true);
    }

    /// Another look: everything is made again.
    pub fn forget(&mut self) {
        (self.made, self.glass) = (None, None);
    }

    /// Draws the card's next moment into its texture. Outside of `BeginDraw`.
    pub fn step(&mut self, gpu: &Gpu, spec: Spec, look: &Look, (stage, scale): (Area, f32), desk: Option<&Desk>, (dt, still): (f32, bool)) -> Result<()> {
        let layout = Layout::new(spec.size, spec.content.level.is_some(), look.text_percent as f32 / 100.0);
        let room = [stage[2] - 60.0, stage[3] - BAR - 2.0 * GAP];
        let fit = (room[1] / layout.size[1]).min(room[0] / layout.size[0]).min(1.0) * scale * part(self.percent);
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
        if let Some(desk) = desk {
            self.make_glass(gpu, look, (stage, scale), desk);
        }
        if self.clock >= END || still {
            (self.playing, self.clock) = (false, END);
        }
        Ok(())
    }

    /// The glass is drawn by the same code as on the screen, over the wallpaper instead of what is behind a window. It stays as it is until
    /// the card is somewhere else.
    fn make_glass(&mut self, gpu: &Gpu, look: &Look, (stage, scale): (Area, f32), desk: &Desk) {
        let Some(m) = &self.made else { return };
        let Some((radius, dark)) = m.painter.glass() else { return self.glass = None };
        let r = m.painter.card_rect();
        let size = [r.right - r.left, r.bottom - r.top];
        let at = on_stage(stage, size.map(|v| v as f32 / scale), self.place);
        let seen = screen(stage).of;
        // Pixels of the wallpaper for each one of the window: 1, unless the window's size was changed.
        let k = desk.size[0] as f32 * seen[2] / (stage[2] * scale);
        let along = |i: usize| (((at[i] - stage[i]) / stage[i + 2] * seen[i + 2] + seen[i]) * desk.size[i] as f32).round() as i32;
        let key = ([along(0), along(1), (size[0] as f32 * k).round() as i32, (size[1] as f32 * k).round() as i32], radius * k, dark, look.glass);
        if self.glass.as_ref().is_some_and(|g| g.0 == key) {
            return;
        }
        let g = look.glass;
        let params = rf_glass::LookParams { frost: g.frost, tint: g.tint, refraction: g.refraction, saturation: g.saturation };
        let [x, y, w, h] = key.0;
        let size = [w.max(1) as u32, h.max(1) as u32];
        let drawn = rf_glass::render_offscreen_look((&desk.pixels, desk.size[0], desk.size[1]), (x, y, size[0], size[1]), radius * k, m.pixels_per_unit * k, dark, &params, true, &[vec![]]);
        let picture = match drawn.map(|mut p| p.pop()) {
            Ok(Some(p)) => glass_picture(gpu, &p, size).inspect_err(|e| log::warn!("the preview's glass cannot be drawn: {e}")).ok(),
            Ok(None) => None,
            Err(e) => {
                log::warn!("the preview has no glass: {e}");
                None
            }
        };
        self.glass = Some((key, picture));
    }

    fn draw_card(&self, gpu: &Gpu, still: bool) -> Result<()> {
        let Some(m) = &self.made else { return Ok(()) };
        let time = if still { FINAL } else { model_time(self.clock) };
        m.painter.paint(gpu, &m.texture, Shot { time, still, spin: 0.0 })
    }

    /// Puts it on its stage. `percent` is the card's size in the settings. With `beside`, the buttons on the stage, only the side of the card
    /// is drawn, and everything else stays as it is.
    pub fn show(&self, ui: &mut Ui, stage: Area, percent: u32, beside: Option<Area>) -> Result<()> {
        let only_card = beside.is_some();
        let size = ui.anim(id("preview size"), part(percent), 0.3);
        let seen = self.made.as_ref().map(|m| {
            let r = m.painter.card_rect();
            let unit = m.size[0] / m.painter_width() * size / m.part;
            let card = on_stage(stage, [(r.right - r.left) as f32 * unit, (r.bottom - r.top) as f32 * unit], self.place);
            (m, r, unit, card)
        });
        // Away from the edge when only this part is drawn: half a pixel drawn over and over would show there.
        let mut part = [stage[0] + 2.0, stage[1] + 2.0, stage[2] - 4.0, stage[3] - 4.0];
        if let (Some((.., card)), Some(b)) = (&seen, beside) {
            if card[0] >= b[0] + b[2] {
                let x = b[0] + b[2] + 2.0;
                (part[2], part[0]) = (part[0] + part[2] - x, x);
            } else if card[0] + card[2] <= b[0] {
                part[2] = b[0] - 2.0 - part[0];
            } else if card[1] >= b[1] + b[3] {
                let y = b[1] + b[3] + 2.0;
                (part[3], part[1]) = (part[1] + part[3] - y, y);
            } else {
                part[3] = b[1] - 2.0 - part[1];
            }
        }
        let d = ui.gpu.d2d.clone();
        // SAFETY: between BeginDraw and EndDraw, on live objects; both clips are taken back.
        unsafe {
            if only_card {
                d.PushAxisAlignedClip(&rect(part), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            }
            ui.desktop(&screen(stage), BAR, 1.0);
            if let Some((m, r, unit, card)) = seen {
                // As the card's own spring does it: quickly there, and softly to rest.
                let here = 1.0 - (1.0 + 14.0 * self.clock) * (-14.0 * self.clock).exp();
                let way = (1.0 - here) * if place::from_top(self.place.0, self.place.1) { -64.0 } else { 64.0 };
                let opacity = unit_of(here);
                d.PushAxisAlignedClip(&rect([stage[0], stage[1], stage[2], stage[3]]), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                if let Some((_, Some(glass))) = &self.glass {
                    d.DrawBitmap(glass, Some(&rect([card[0], card[1] + way, card[2], card[3]])), opacity, D2D1_INTERPOLATION_MODE_LINEAR, None, None);
                }
                let [w, h] = m.size.map(|v| v * size / m.part);
                let at = [card[0] - r.left as f32 * unit, card[1] - r.top as f32 * unit + way, w, h];
                d.DrawBitmap(&m.picture, Some(&rect(at)), opacity, D2D1_INTERPOLATION_MODE_LINEAR, None, None);
                d.PopAxisAlignedClip();
            }
            if only_card {
                d.PopAxisAlignedClip();
            }
        }
        Ok(())
    }
}

fn unit_of(here: f32) -> f32 {
    unit(here * 1.25)
}

impl Made {
    fn painter_width(&self) -> f32 {
        // SAFETY: a question about a live bitmap.
        unsafe { self.picture.GetPixelSize() }.width as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_and_its_buttons_never_meet() {
        use Position::*;
        let stage = [238.0, 78.0, 678.0, 280.0];
        for position in [TopLeft, TopCenter, TopRight, BottomLeft, BottomCenter, BottomRight] {
            for size in [[410.0, 140.0], [186.0, 214.0]] {
                let (c, b) = (on_stage(stage, size, (position, [0; 2])), buttons(stage, (position, [0; 2]), 230.0));
                let apart = c[0] + c[2] <= b[0] || b[0] + b[2] <= c[0] || c[1] + c[3] <= b[1] || b[1] + b[3] <= c[1];
                assert!(apart || position == TopCenter || position == BottomCenter, "{position:?} {size:?}: {c:?} {b:?}");
                assert!(c[1] + c[3] <= stage[1] + stage[3] - BAR && c[0] + c[2] <= stage[0] + stage[2]);
            }
        }
    }
}
