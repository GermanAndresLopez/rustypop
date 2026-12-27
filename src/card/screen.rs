//! What the screens of the phone, the tablet, the watch and the speaker show: drawn with Direct2D into a small texture while it moves.

use std::cell::Cell;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_F, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_CAP_STYLE_ROUND, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE,
    D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2, D2D1_LINE_JOIN_ROUND, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1_SWEEP_DIRECTION_CLOCKWISE, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, ID2D1Bitmap1, ID2D1RenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::Direct3D11::{D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_TEXTURE2D_DESC, ID3D11ShaderResourceView};
use windows::Win32::Graphics::DirectWrite::{DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL, IDWriteTextFormat};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::core::{HSTRING, Result};
use windows_numerics::{Matrix3x2, Vector2};

use super::anim::{ease_out, unit};
use super::gpu::{Gpu, bitmap, given, text_format};
use super::models::{Finish, ScreenKind};

/// Nothing on a screen moves after this second.
const RESTS: f32 = 3.0;

pub struct Screen {
    kind: ScreenKind,
    finish: Finish,
    /// The size it is laid out for, and the part of it that the texture has.
    size: [f32; 2],
    scale: f32,
    target: ID2D1Bitmap1,
    view: ID3D11ShaderResourceView,
    brush: ID2D1SolidColorBrush,
    round: ID2D1StrokeStyle,
    clock: (HSTRING, IDWriteTextFormat),
    /// The step that was drawn last: a screen is drawn at most 24 times a second.
    last: Cell<i32>,
}

fn rgb(v: u32, a: f32) -> D2D1_COLOR_F {
    let c = |s: u32| ((v >> s) & 255) as f32 / 255.0;
    D2D1_COLOR_F { r: c(16), g: c(8), b: c(0), a }
}

impl Screen {
    /// `height` is the picture's: a screen needs no more detail than what is seen of it.
    pub fn new(gpu: &Gpu, kind: ScreenKind, finish: Finish, height: u32) -> Result<Screen> {
        let (size, seen, clock): ([f32; 2], f32, f32) = match kind {
            ScreenKind::Phone => ([512.0, 1080.0], 0.9, 132.0),
            ScreenKind::Tablet => ([1024.0, 720.0], 0.75, 92.0),
            ScreenKind::Watch => ([560.0, 560.0], 0.55, 100.0),
            ScreenKind::Speaker => ([256.0, 256.0], 0.5, 30.0),
        };
        let scale = (height as f32 * seen / size[1]).clamp(0.05, 1.0);
        let desc = D3D11_TEXTURE2D_DESC {
            Width: (size[0] * scale).ceil() as u32,
            Height: (size[1] * scale).ceil() as u32,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            ..Default::default()
        };
        let (mut texture, mut view) = (None, None);
        // SAFETY: creation calls on live devices; every description outlives its call. The clock is only read.
        unsafe {
            gpu.device.CreateTexture2D(&desc, None, Some(&mut texture))?;
            let texture = given(texture)?;
            gpu.device.CreateShaderResourceView(&texture, None, Some(&mut view))?;
            let style = D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, ..Default::default() };
            let now = GetLocalTime();
            Ok(Screen {
                kind,
                finish,
                size,
                scale,
                target: bitmap(gpu, &texture, 1.0, true)?,
                view: given(view)?,
                brush: gpu.d2d.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?,
                round: gpu.d2d.GetFactory()?.CreateStrokeStyle(&style, None)?,
                clock: (HSTRING::from(format!("{}:{:02}", now.wHour, now.wMinute)), text_format(gpu, "Segoe UI", DWRITE_FONT_WEIGHT_SEMI_BOLD, clock, kind != ScreenKind::Tablet)?),
                last: Cell::new(-1),
            })
        }
    }

    /// The screen as it is at second `t`.
    pub fn show(&self, gpu: &Gpu, t: f32) -> Result<ID3D11ShaderResourceView> {
        // The light on the speaker moves on for as long as it plays.
        let t = if self.kind == ScreenKind::Speaker { t } else { t.min(RESTS) };
        let step = (t * 24.0).round() as i32;
        if step != self.last.replace(step) {
            let d = &gpu.d2d;
            // SAFETY: drawing between Begin and End on a target of the same device, which is let go afterwards.
            unsafe {
                d.SetDpi(96.0, 96.0);
                d.SetTarget(&self.target);
                d.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                d.BeginDraw();
                d.Clear(None);
                d.SetTransform(&Matrix3x2 { M11: self.scale, M12: 0.0, M21: 0.0, M22: self.scale, M31: 0.0, M32: 0.0 });
                let drawn = self.draw(d, step as f32 / 24.0);
                d.SetTransform(&Matrix3x2::identity());
                let ended = d.EndDraw(None, None);
                d.SetTarget(None);
                drawn.and(ended)?;
            }
        }
        Ok(self.view.clone())
    }

    /// # Safety
    /// Between `BeginDraw` and `EndDraw` of `d`.
    unsafe fn draw(&self, d: &ID2D1RenderTarget, t: f32) -> Result<()> {
        let [w, h] = self.size;
        let f = self.finish;
        // SAFETY: the caller has begun the drawing; everything used belongs to this device.
        unsafe {
            match self.kind {
                ScreenKind::Phone => {
                    let on = ease_out((t - 0.45) / 0.5);
                    self.wall(d, on)?;
                    self.time(d, [0.0, 120.0, w, 290.0], on);
                    self.arc(d, [w / 2.0, 620.0], 120.0, 1.0, 20.0, rgb(0xffffff, 0.22 * on))?;
                    self.arc(d, [w / 2.0, 620.0], 120.0, 0.72 * ease_out((t - 0.8) / 1.1), 20.0, rgb(0xffffff, on))?;
                    let c = w / 2.0;
                    let bolt = [[14.0, 556.0], [-40.0, 634.0], [-4.0, 634.0], [-14.0, 690.0], [40.0, 610.0], [4.0, 610.0]].map(|p| [c + p[0], p[1]]);
                    self.shape(d, &bolt, None, rgb(0xffffff, on))
                }
                ScreenKind::Tablet => {
                    let on = ease_out((t - 0.35) / 0.5);
                    self.wall(d, on)?;
                    self.time(d, [70.0, 50.0, w, 170.0], on);
                    for i in 0..8 {
                        let k = ease_out((t - 0.6 - i as f32 * 0.03) / 0.4);
                        let (color, a) = [(0xffffff, 1.0), (f.light, 1.0), (0xffffff, 0.35), (0x000000, 0.6)][i % 4];
                        let (x, y) = (74.0 + (i % 4) as f32 * 132.0, if i > 3 { 470.0 } else { 330.0 } + 14.0 * (1.0 - k));
                        self.tile(d, [x, y, 100.0, 100.0], 26.0, rgb(color, a * on * k));
                    }
                    self.tile(d, [640.0, 330.0, 310.0, 240.0], 34.0, rgb(0xffffff, 0.22 * on));
                    let n = (60.0 * unit((t - 1.0) / 1.1)) as usize;
                    let line: Vec<[f32; 2]> = (0..=n).map(|i| i as f32 / 60.0).map(|a| [680.0 + a * 230.0, 450.0 - (a * 9.0).sin() * 46.0 * (1.0 - a * 0.4)]).collect();
                    if n > 0 { self.shape(d, &line, Some(9.0), rgb(0xffffff, on)) } else { Ok(()) }
                }
                ScreenKind::Watch => {
                    let on = ease_out((t - 0.35) / 0.4);
                    self.brush.SetColor(&rgb(0x040406, 1.0));
                    d.FillRectangle(&D2D_RECT_F { left: 0.0, top: 0.0, right: w, bottom: h }, &self.brush);
                    for (i, (r, color, part)) in [(232.0, f.light, 0.82), (196.0, f.body, 0.64), (160.0, 0xffffff, 0.42)].into_iter().enumerate() {
                        self.arc(d, [280.0, 280.0], r, 1.0, 26.0, rgb(color, 0.2 * on))?;
                        self.arc(d, [280.0, 280.0], r, part * ease_out((t - 0.55 - i as f32 * 0.1) / 1.1), 26.0, rgb(color, on))?;
                    }
                    self.time(d, [0.0, 210.0, w, 350.0], on);
                    Ok(())
                }
                ScreenKind::Speaker => {
                    for i in 0..5 {
                        let k = i as f32;
                        let (a, r) = (t * 2.1 + k * 1.26, 34.0 + 12.0 * (t * 3.0 + k).sin());
                        let color = [f.light, f.body, 0xffffff, f.light, 0xffffff][i];
                        self.spot(d, [128.0 + a.cos() * 34.0, 128.0 + a.sin() * 34.0], r * 1.9, rgb(color, 0.82))?;
                    }
                    Ok(())
                }
            }
        }
    }

    /// Soft spots of the device's colours.
    unsafe fn wall(&self, d: &ID2D1RenderTarget, on: f32) -> Result<()> {
        let [w, h] = self.size;
        // SAFETY: as in `draw`.
        unsafe {
            self.brush.SetColor(&rgb(0x050507, 1.0));
            d.FillRectangle(&D2D_RECT_F { left: 0.0, top: 0.0, right: w, bottom: h }, &self.brush);
            for (x, y, r, color) in [(0.2, 0.15, 0.9, rgb(self.finish.body, on)), (0.95, 0.45, 0.8, rgb(self.finish.light, on)), (0.3, 1.0, 0.8, rgb(self.finish.body, on)), (0.8, 0.95, 0.5, rgb(0xffffff, 0.4 * on))] {
                self.spot(d, [x * w, y * h], r * w.max(h) * 0.75, color)?;
            }
        }
        Ok(())
    }

    unsafe fn spot(&self, d: &ID2D1RenderTarget, at: [f32; 2], r: f32, color: D2D1_COLOR_F) -> Result<()> {
        let stops = [D2D1_GRADIENT_STOP { position: 0.0, color }, D2D1_GRADIENT_STOP { position: 1.0, color: D2D1_COLOR_F { a: 0.0, ..color } }];
        let center = Vector2 { X: at[0], Y: at[1] };
        // SAFETY: as in `draw`; the stops outlive the call.
        unsafe {
            let stops = d.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let brush = d.CreateRadialGradientBrush(&D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center, gradientOriginOffset: Vector2::default(), radiusX: r, radiusY: r }, None, &stops)?;
            d.FillEllipse(&D2D1_ELLIPSE { point: center, radiusX: r, radiusY: r }, &brush);
        }
        Ok(())
    }

    unsafe fn tile(&self, d: &ID2D1RenderTarget, [x, y, w, h]: [f32; 4], r: f32, color: D2D1_COLOR_F) {
        // SAFETY: as in `draw`.
        unsafe {
            self.brush.SetColor(&color);
            d.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            d.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h }, radiusX: r, radiusY: r }, &self.brush);
        }
    }

    unsafe fn time(&self, d: &ID2D1RenderTarget, [left, top, right, bottom]: [f32; 4], on: f32) {
        // SAFETY: as in `draw`.
        unsafe {
            self.brush.SetColor(&rgb(0xffffff, on));
            d.DrawText(&self.clock.0, &self.clock.1, &D2D_RECT_F { left, top, right, bottom }, &self.brush, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
        }
    }

    /// The first `part` of a circle, from the top.
    unsafe fn arc(&self, d: &ID2D1RenderTarget, c: [f32; 2], r: f32, part: f32, width: f32, color: D2D1_COLOR_F) -> Result<()> {
        // SAFETY: as in `draw`; the figure is ended and closed before it is drawn.
        unsafe {
            self.brush.SetColor(&color);
            if part >= 0.999 {
                d.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: c[0], Y: c[1] }, radiusX: r, radiusY: r }, &self.brush, width, None);
                return Ok(());
            }
            let at = |a: f32| Vector2 { X: c[0] + r * a.cos(), Y: c[1] + r * a.sin() };
            let angle = part.max(0.001) * TAU;
            let path = d.GetFactory()?.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.BeginFigure(at(-FRAC_PI_2), D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: at(angle - FRAC_PI_2),
                size: D2D_SIZE_F { width: r, height: r },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if angle > PI { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
            d.DrawGeometry(&path, &self.brush, width, &self.round);
        }
        Ok(())
    }

    /// Corners joined by lines: filled, or a line of some width.
    unsafe fn shape(&self, d: &ID2D1RenderTarget, points: &[[f32; 2]], line: Option<f32>, color: D2D1_COLOR_F) -> Result<()> {
        let points: Vec<Vector2> = points.iter().map(|p| Vector2 { X: p[0], Y: p[1] }).collect();
        let Some((first, rest)) = points.split_first() else { return Ok(()) };
        // SAFETY: as in `draw`; the figure is ended and closed before it is drawn.
        unsafe {
            self.brush.SetColor(&color);
            let path = d.GetFactory()?.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.BeginFigure(*first, if line.is_some() { D2D1_FIGURE_BEGIN_HOLLOW } else { D2D1_FIGURE_BEGIN_FILLED });
            sink.AddLines(rest);
            sink.EndFigure(if line.is_some() { D2D1_FIGURE_END_OPEN } else { D2D1_FIGURE_END_CLOSED });
            sink.Close()?;
            match line {
                Some(width) => d.DrawGeometry(&path, &self.brush, width, &self.round),
                None => d.FillGeometry(&path, &self.brush, None),
            }
        }
        Ok(())
    }
}
