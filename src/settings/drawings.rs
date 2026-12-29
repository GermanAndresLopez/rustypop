//! The pictures with which the settings explain themselves: a small desktop, notifications on it, and the devices.

use std::path::{Path, PathBuf};

use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_BRUSH_PROPERTIES1, D2D1_BITMAP_PROPERTIES1, D2D1_BRUSH_PROPERTIES, D2D1_EXTEND_MODE_CLAMP, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_ROUNDED_RECT,
    ID2D1Bitmap1,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::WindowsAndMessaging::{SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW};
use windows::core::Result;
use windows_numerics::Matrix3x2;

use super::ui::{SMALL, Ui, between, rect};
use crate::card::Area;
use crate::card::gpu::Gpu;
use crate::card::models::Kind;
use crate::card::picture::{self, Source};
use crate::config::{CardStyle, ModelStyle};
use crate::look::Color;

/// All models beside each other, made by `film.rs`: first one of each kind, then the gamepad in the other styles.
const MODELS: &[u8] = include_bytes!("../../assets/models.png");
pub const COLUMNS: usize = 5;
pub const CELL: u32 = 112;

pub fn rgb(v: u32) -> Color {
    Color { r: (v >> 16) as u8, g: (v >> 8) as u8, b: v as u8, a: 255 }
}

/// The user's wallpaper. It is only read, and never leaves this window.
pub fn own_wallpaper() -> Option<PathBuf> {
    let mut path = [0u16; 512];
    // SAFETY: the buffer is given with its length in characters.
    unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, path.len() as u32, Some(path.as_mut_ptr().cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) }.ok()?;
    let named = String::from_utf16_lossy(&path[..path.iter().position(|c| *c == 0)?]);
    // Without a name the desktop has a plain colour. Windows keeps a copy in the size of the screen, which is read faster.
    let copy = std::env::var_os("APPDATA").map(|d| Path::new(&d).join("Microsoft/Windows/Themes/TranscodedWallpaper"));
    (!named.is_empty()).then(|| copy.filter(|c| c.is_file()).unwrap_or_else(|| named.into()))
}

/// The picture on the desktop.
pub struct Desk {
    /// Blue, green, red and an alpha of 255.
    pub pixels: Vec<u8>,
    pub size: [u32; 2],
    picture: ID2D1Bitmap1,
    /// The same without anything sharp.
    soft: ID2D1Bitmap1,
    time: String,
}

fn upload(gpu: &Gpu, pixels: &[u8], [width, height]: [u32; 2]) -> Result<ID2D1Bitmap1> {
    let props = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0, ..Default::default() };
    debug_assert_eq!(pixels.len(), (width * height * 4) as usize);
    // SAFETY: every caller gives four bytes for each pixel; they are copied.
    unsafe { gpu.d2d.CreateBitmap(D2D_SIZE_U { width, height }, Some(pixels.as_ptr().cast()), width * 4, &props) }
}

/// Evening over some hills: for who has no wallpaper, and for the pictures of the README.
pub fn hills([w, h]: [u32; 2]) -> Vec<u8> {
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t.clamp(0.0, 1.0));
    let color = |v: u32| [(v >> 16 & 255) as f32, (v >> 8 & 255) as f32, (v & 255) as f32];
    let sky = [(0.0, color(0x24356f)), (0.34, color(0x6d5bb0)), (0.56, color(0xd9789c)), (0.74, color(0xffb98a))];
    // Where each one begins, how high its waves are, how many, and its colours above and below.
    let ridges = [(0.56, 0.050, 5.1, 0.4, 0x8d63ae, 0xb77aa8), (0.65, 0.060, 3.7, 2.1, 0x5d4c9c, 0x8a62a6), (0.75, 0.055, 4.4, 4.0, 0x3a3b86, 0x5c4f9a), (0.86, 0.050, 3.1, 1.2, 0x1f2659, 0x343a7c)];
    let mut out = vec![255u8; (w * h * 4) as usize];
    for x in 0..w {
        let u = x as f32 / w as f32;
        let tops = ridges.map(|(at, high, many, off, ..)| at + high * ((u * many + off).sin() + 0.45 * (u * many * 2.3 + off * 1.7).sin()));
        for y in 0..h {
            let v = y as f32 / h as f32;
            let i = sky.windows(2).position(|s| v < s[1].0).unwrap_or(sky.len() - 2);
            let mut c = mix(sky[i].1, sky[i + 1].1, (v - sky[i].0) / (sky[i + 1].0 - sky[i].0));
            let far = ((u - 0.3) * w as f32 / h as f32).hypot(v - 0.5);
            c = mix(c, color(0xffe3b8), 0.75 * (-far * far * 26.0).exp());
            c = mix(c, color(0xfff3dc), (0.075 - far) * h as f32);
            for (top, r) in tops.iter().zip(&ridges) {
                c = mix(c, mix(color(r.4), color(r.5), (v - top) * 5.0), (v - top) * h as f32);
            }
            let at = ((y * w + x) * 4) as usize;
            for k in 0..3 {
                out[at + k] = c[2 - k] as u8;
            }
        }
    }
    out
}

/// Small enough that enlarging it again makes it soft.
fn softened(pixels: &[u8], [w, h]: [u32; 2]) -> (Vec<u8>, [u32; 2]) {
    let part = (w / 26).max(1);
    let small = [w.div_ceil(part), h.div_ceil(part)];
    let mut out = Vec::with_capacity((small[0] * small[1] * 4) as usize);
    for y in 0..small[1] {
        for x in 0..small[0] {
            let (mut sum, mut n) = ([0u32; 4], 0);
            for py in (y * part..((y + 1) * part).min(h)).step_by(2) {
                for px in (x * part..((x + 1) * part).min(w)).step_by(2) {
                    let at = ((py * w + px) * 4) as usize;
                    (0..4).for_each(|k| sum[k] += pixels[at + k] as u32);
                    n += 1;
                }
            }
            out.extend(sum.map(|s| (s / n.max(1)) as u8));
        }
    }
    (out, small)
}

impl Desk {
    /// `file` is the wallpaper; without it, or if it cannot be read, one is drawn.
    pub fn new(gpu: &Gpu, size: [u32; 2], file: Option<&Path>) -> Result<Desk> {
        let read = file.and_then(|f| picture::read(Source::File(f), Some(size)).inspect_err(|e| log::info!("the wallpaper cannot be read: {e}")).ok());
        let mut pixels = read.map_or_else(|| hills(size), |r| r.0);
        pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
        let (soft, small) = softened(&pixels, size);
        // SAFETY: a question without arguments.
        let now = unsafe { GetLocalTime() };
        let time = if file.is_some() { format!("{:02}:{:02}", now.wHour, now.wMinute) } else { "14:02".into() };
        Ok(Desk { picture: upload(gpu, &pixels, size)?, soft: upload(gpu, &soft, small)?, pixels, size, time })
    }
}

pub fn glass_picture(gpu: &Gpu, pixels: &[u8], size: [u32; 2]) -> Result<ID2D1Bitmap1> {
    upload(gpu, pixels, size)
}

/// A piece of the desktop, drawn somewhere: `of` is the part of the wallpaper that is seen, from 0 to 1.
#[derive(Clone, Copy)]
pub struct Screen {
    pub a: Area,
    pub of: Area,
    pub radius: f32,
}

impl Screen {
    /// All of the wallpaper that fits, a little below its middle.
    pub fn new(a: Area, radius: f32) -> Screen {
        let part = (a[3] / a[2] * 16.0 / 9.0).min(1.0);
        let wide = (a[2] / a[3] * 9.0 / 16.0).min(1.0);
        Screen { a, of: [(1.0 - wide) * 0.5, (1.0 - part) * 0.6, wide, part], radius }
    }

    fn part(&self, b: Area) -> Area {
        let (kx, ky) = (self.of[2] / self.a[2], self.of[3] / self.a[3]);
        [self.of[0] + (b[0] - self.a[0]) * kx, self.of[1] + (b[1] - self.a[1]) * ky, b[2] * kx, b[3] * ky]
    }
}

/// Which picture of the models shows this one.
pub fn model_of(kind: Kind, style: ModelStyle) -> usize {
    match style {
        ModelStyle::Premium => Kind::ALL.iter().position(|k| *k == kind).unwrap_or(0),
        ModelStyle::Retro => Kind::ALL.len(),
        ModelStyle::Clay => Kind::ALL.len() + 1,
        ModelStyle::Hologram => Kind::ALL.len() + 2,
    }
}

impl Ui {
    /// The wallpaper in `a`; `of` is the part of it.
    fn paper(&self, a: Area, of: Area, radius: f32, soft: bool, opacity: f32) {
        let Some(desk) = &self.desk else { return self.fill(a, radius, rgb(0x55609f), opacity) };
        let picture = if soft { &desk.soft } else { &desk.picture };
        // SAFETY: between BeginDraw and EndDraw, a bitmap and a brush of this context.
        unsafe {
            let size = picture.GetSize();
            let (kx, ky) = (a[2] / (of[2] * size.width), a[3] / (of[3] * size.height));
            let place = Matrix3x2 { M11: kx, M12: 0.0, M21: 0.0, M22: ky, M31: a[0] - of[0] * size.width * kx, M32: a[1] - of[1] * size.height * ky };
            let how = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_INTERPOLATION_MODE_LINEAR };
            if let Ok(brush) = self.gpu.d2d.CreateBitmapBrush(picture, Some(&how), Some(&D2D1_BRUSH_PROPERTIES { opacity, transform: place })) {
                self.gpu.d2d.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(a), radiusX: radius, radiusY: radius }, &brush);
            }
        }
    }

    /// A desktop with its taskbar, `bar` high. `tray`: how much of RustyPop's icon is seen in it.
    pub fn desktop(&mut self, s: &Screen, bar: f32, tray: f32) {
        self.paper(s.a, s.of, s.radius, false, 1.0);
        if bar <= 0.0 {
            return;
        }
        let strip = [s.a[0], s.a[1] + s.a[3] - bar, s.a[2], bar];
        let (whole, of, radius) = (s.a, s.of, s.radius);
        self.clipped(strip, |ui| {
            // Drawn as large as the desktop, so that its corners are the same.
            ui.paper(whole, of, radius, true, 1.0);
            ui.fill(whole, radius, rgb(0x0d1020), 0.62);
        });
        let (step, size, y) = (bar * 0.86, bar * 0.5, strip[1] + bar * 0.25);
        let apps = [0xffffff, 0x4aa3ff, 0xffc14a, 0x46c98b, 0xff6f61, 0xa884ff];
        let left = strip[0] + (strip[2] - step * apps.len() as f32) / 2.0;
        for (i, c) in apps.into_iter().enumerate() {
            let x = left + i as f32 * step + (step - size) / 2.0;
            self.fill([x, y, size, size], if i == 0 { size / 2.0 } else { size * 0.28 }, rgb(c), 0.92);
        }
        let right = strip[0] + strip[2] - bar * 0.4;
        let clock = if bar >= 24.0 {
            let time = self.desk.as_ref().map_or(String::new(), |d| d.time.clone());
            let w = self.measure(&time, SMALL, 90.0)[0];
            self.label(&time, SMALL, [right - w, strip[1], w + 2.0, bar], rgb(0xffffff));
            w
        } else {
            self.fill([right - bar * 1.1, strip[1] + bar * 0.42, bar * 1.1, bar * 0.16], bar * 0.08, rgb(0xffffff), 0.8);
            bar * 1.1
        };
        if tray > 0.01 {
            let size = bar * 0.6 * (0.6 + 0.4 * tray);
            let middle = [right - clock - bar * 0.62, strip[1] + bar / 2.0];
            self.logo([middle[0] - size / 2.0, middle[1] - size / 2.0, size, size], tray);
        }
    }

    /// One of the pictures of the devices, in the middle of `a`.
    pub fn device(&mut self, model: usize, a: Area, opacity: f32) {
        if self.models.is_none() {
            let read = picture::read(Source::Bytes(MODELS), None).and_then(|(pixels, size)| upload(&self.gpu, &pixels, size));
            self.models = read.inspect_err(|e| log::warn!("the pictures of the devices cannot be read: {e}")).ok();
        }
        let Some(all) = &self.models else { return };
        let size = a[2].min(a[3]);
        let to = [a[0] + (a[2] - size) / 2.0, a[1] + (a[3] - size) / 2.0, size, size];
        let (x, y) = ((model % COLUMNS) as f32 * CELL as f32, (model / COLUMNS) as f32 * CELL as f32);
        let from = D2D_RECT_F { left: x, top: y, right: x + CELL as f32, bottom: y + CELL as f32 };
        // SAFETY: between BeginDraw and EndDraw, a bitmap of this context.
        unsafe { self.gpu.d2d.DrawBitmap(all, Some(&rect(to)), opacity, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, Some(&from), None) };
    }

    /// A notification, small, on the desktop `s`. Without its background only what stands on it is drawn.
    pub fn small_card(&mut self, s: &Screen, a: Area, style: CardStyle, light: bool, model: usize) {
        let white = rgb(0xffffff);
        let [x, y, w, h] = a;
        let large = h > w * 0.6;
        let radius = if large { w * 0.1 } else { h * 0.23 };
        let light = match style {
            CardStyle::Light => true,
            CardStyle::Auto | CardStyle::Glass => light,
            _ => false,
        };
        if style != CardStyle::None {
            for i in 1..=3 {
                let g = i as f32 * h * 0.022;
                self.fill([x - g, y - g + h * 0.04, w + 2.0 * g, h + 2.0 * g], radius + g, rgb(0), 0.09);
            }
        }
        match style {
            CardStyle::Glass => {
                self.paper(a, s.part(a), radius, true, 1.0);
                self.fill(a, radius, if light { white } else { rgb(0x101018) }, if light { 0.38 } else { 0.24 });
                self.outline([x + 0.5, y + 0.5, w - 1.0, h - 1.0], radius, 1.0, white, 0.5);
            }
            CardStyle::None => {}
            _ => {
                let c = match style {
                    CardStyle::Light => 0xffffff,
                    CardStyle::Black => 0,
                    CardStyle::Auto if light => 0xffffff,
                    _ => 0x1c1c20,
                };
                self.fill(a, radius, rgb(c), 1.0);
                self.outline([x + 0.5, y + 0.5, w - 1.0, h - 1.0], radius, 1.0, if light { rgb(0) } else { white }, 0.12);
            }
        }
        let ink = if light { rgb(0x1b1b1f) } else { white };
        let line = |ui: &Ui, mut l: Area, c: Color, o: f32| {
            if large {
                l[0] = x + (w - l[2]) / 2.0;
            }
            ui.fill(l, l[3] / 2.0, c, o);
        };
        let (left, top, unit) = if large { (x, y + h * 0.66, w * 1.1) } else { (x + w * 0.37, y + h * 0.27, w) };
        self.device(model, if large { [x, y + h * 0.03, w, h * 0.6] } else { [x + w * 0.02, y + h * 0.05, h * 0.9, h * 0.9] }, 1.0);
        let step = unit * 0.075;
        line(self, [left, top, unit * 0.38, unit * 0.042], ink, 0.95);
        line(self, [left, top + step, unit * 0.25, unit * 0.032], ink, 0.55);
        line(self, [left, top + step * 2.1, unit * 0.42, unit * 0.026], ink, 0.22);
        line(self, [left, top + step * 2.1, unit * if large { 0.42 } else { 0.32 }, unit * 0.026], rgb(0x30b859), 1.0);
    }

    /// A white sign on a coloured ground, as in the list of pages and beside the switches.
    pub fn badge(&mut self, glyph: &str, color: u32, a: Area) {
        self.fill(a, a[3] * 0.28, rgb(color), 1.0);
        // A little light from above.
        self.fill([a[0], a[1], a[2], a[3] / 2.0], a[3] * 0.28, rgb(0xffffff), 0.10);
        let size = (a[3] * 0.54).round() as u32;
        self.label(glyph, super::ui::Type::sign(size), a, rgb(0xffffff));
    }

    /// Whether something is told: a bell, or a bell that is crossed out.
    pub fn bell(&mut self, x: f32, y: f32, on: bool) {
        let c = self.colors;
        let a = [x - 10.0, y - 10.0, 20.0, 20.0];
        self.fill(a, 10.0, c.card, 1.0);
        self.fill([a[0] + 1.5, a[1] + 1.5, 17.0, 17.0], 8.5, if on { rgb(0x30a852) } else { between(c.card, c.text, 0.34) }, 1.0);
        self.label(if on { "\u{e73e}" } else { "\u{e711}" }, super::ui::Type::sign(9), a, rgb(0xffffff));
    }
}
