//! The pictures of the README, only in builds for development: `rustypop --film assets`. Everything is drawn by the program's own code,
//! with made-up devices, and written as PNG and GIF. The GIF encoder is ours too: one palette for the whole film, and of each picture only
//! what has changed.

use std::collections::HashMap;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Mutex;

use windows::core::Result;

use crate::card::anim::{FINAL, model_time};
use crate::card::gpu::Gpu;
use crate::card::models::Kind;
use crate::card::painter::{Card, Painter};
use crate::card::picture::{Canvas, write_png};
use crate::card::scene::Shot;
use crate::card::{Content, Layout, Skin};
use crate::cards::example;
use crate::config::{CardSize, CardStyle, ModelStyle, Settings, Tone};
use crate::lang::Lang;
use crate::look::Look;
use crate::settings::drawings::{CELL, COLUMNS, hills, model_of};
use crate::settings::{self, Page, Start};

/// Seconds between two pictures of a film, and the same for GIF, in hundredths.
const STEP: f32 = 0.06;
const DELAY: u16 = 6;
const STYLES: [ModelStyle; 4] = [ModelStyle::Premium, ModelStyle::Retro, ModelStyle::Clay, ModelStyle::Hologram];
const STYLE_NAMES: [&str; 4] = ["Premium", "Retro", "Clay", "Hologram"];

type Rgb = [u8; 3];

/// A picture without holes.
#[derive(Clone)]
struct Sheet {
    size: [usize; 2],
    pixels: Vec<Rgb>,
}

impl Sheet {
    fn new(size: [usize; 2], color: impl Fn(f32, f32) -> Rgb) -> Sheet {
        let at = |i: usize| color((i % size[0]) as f32 / size[0] as f32, (i / size[0]) as f32 / size[1] as f32);
        Sheet { size, pixels: (0..size[0] * size[1]).map(at).collect() }
    }

    /// Lays a drawn picture over it.
    fn lay(&mut self, drawn: &[u8], size: [u32; 2], at: [i32; 2], opacity: f32) {
        for (i, p) in drawn.as_chunks::<4>().0.iter().enumerate() {
            let (x, y) = ((i as u32 % size[0]) as i32 + at[0], (i as u32 / size[0]) as i32 + at[1]);
            if x < 0 || y < 0 || x >= self.size[0] as i32 || y >= self.size[1] as i32 || p[3] == 0 {
                continue;
            }
            let to = &mut self.pixels[y as usize * self.size[0] + x as usize];
            let left = 1.0 - p[3] as f32 / 255.0 * opacity;
            *to = [0, 1, 2].map(|c| (p[2 - c] as f32 * opacity + to[c] as f32 * left).round().min(255.0) as u8);
        }
    }

    /// Hills in the evening; with a taskbar that is `bar` high.
    fn desktop(size: [usize; 2], bar: usize) -> Sheet {
        let of = hills(size.map(|v| v as u32));
        let mut s = Sheet { size, pixels: of.as_chunks::<4>().0.iter().map(|p| [p[2], p[1], p[0]]).collect() };
        for p in &mut s.pixels[(size[1] - bar) * size[0]..] {
            *p = [0, 1, 2].map(|i| (p[i] as f32 * 0.38 + [13.0, 16.0, 32.0][i] * 0.62) as u8);
        }
        let apps: [Rgb; 6] = [[255, 255, 255], [74, 163, 255], [255, 193, 74], [70, 201, 139], [255, 111, 97], [168, 132, 255]];
        let (step, r) = (bar as f32 * 0.86, bar as f32 * 0.24);
        for (i, c) in apps.into_iter().enumerate().filter(|_| bar > 0) {
            let middle = [size[0] as f32 / 2.0 + (i as f32 - 2.5) * step, size[1] as f32 - bar as f32 / 2.0];
            let corner = if i == 0 { r } else { r * 0.5 };
            for y in size[1] - bar..size[1] {
                for x in (middle[0] - r - 2.0) as usize..(middle[0] + r + 2.0) as usize {
                    let out = [(x as f32 + 0.5 - middle[0]).abs() - r + corner, (y as f32 + 0.5 - middle[1]).abs() - r + corner].map(|v| v.max(0.0));
                    let part = (corner - out[0].hypot(out[1]) + 0.5).clamp(0.0, 1.0);
                    let to = &mut s.pixels[y * size[0] + x];
                    *to = [0, 1, 2].map(|k| (to[k] as f32 + (c[k] as f32 - to[k] as f32) * part) as u8);
                }
            }
        }
        s
    }

    fn png(&self, out: &Path) -> Result<()> {
        let pixels: Vec<u8> = self.pixels.iter().flat_map(|[r, g, b]| [*b, *g, *r, 255]).collect();
        write_png(&pixels, self.size.map(|v| v as u32), out)
    }
}

/// A card that can be drawn at any moment of its life.
struct Actor {
    painter: Painter,
    canvas: Canvas,
}

struct Role {
    kind: Kind,
    style: ModelStyle,
    tone: Option<Tone>,
    card: CardStyle,
    size: CardSize,
    content: Content,
    scale: f32,
}

impl Actor {
    fn new(gpu: &Gpu, r: &Role, look: &Look) -> Result<Actor> {
        let layout = Layout::new(r.size, r.content.level.is_some(), 1.0);
        let card = Card { kind: r.kind, model_style: r.style, tone: r.tone, content: &r.content, layout, skin: Skin::new(r.card, look), font: &look.font, scale: r.scale };
        Ok(Actor { painter: Painter::new(gpu, &card)?, canvas: Canvas::new(gpu, card.window_size())? })
    }

    /// The glass of this card over the sheet as it is now, by the same code as on the screen; nothing if it has none.
    fn glass(&self, sheet: &Sheet, at: [i32; 2], scale: f32, look: &Look) -> Option<(Vec<u8>, [u32; 2])> {
        let (radius, dark) = self.painter.glass()?;
        let r = self.painter.card_rect();
        let size = [(r.right - r.left) as u32, (r.bottom - r.top) as u32];
        let under: Vec<u8> = sheet.pixels.iter().flat_map(|[r, g, b]| [*b, *g, *r, 255]).collect();
        let g = look.glass;
        let params = rf_glass::LookParams { frost: g.frost, tint: g.tint, refraction: g.refraction, saturation: g.saturation };
        let whole = sheet.size.map(|v| v as u32);
        let drawn = rf_glass::render_offscreen_look((&under, whole[0], whole[1]), (at[0], at[1], size[0], size[1]), radius, scale, dark, &params, true, &[vec![]]);
        drawn.inspect_err(|e| log::warn!("no glass: {e}")).ok()?.pop().map(|p| (p, size))
    }

    /// Lays the card on a sheet, its body at `at`.
    fn play(&self, gpu: &Gpu, sheet: &mut Sheet, at: [i32; 2], time: f32, opacity: f32) -> Result<()> {
        self.painter.paint(gpu, &self.canvas.target, Shot { time, still: false, spin: 0.0 })?;
        let r = self.painter.card_rect();
        sheet.lay(&self.canvas.pixels(gpu)?, self.canvas.size, [at[0] - r.left, at[1] - r.top], opacity);
        Ok(())
    }
}

pub fn make(folder: &Path) -> ExitCode {
    let parts: [fn(&Path, Lang) -> Result<()>; 4] = [film_of_styles, film_of_settings, film_of_cards, pictures];
    let langs: Vec<Lang> = [Lang::ENGLISH].into_iter().chain(Lang::named("es")).collect();
    let work = Mutex::new(parts.iter().flat_map(|p| langs.iter().map(move |l| (*p, *l))));
    let next = || work.lock().ok().and_then(|mut w| w.next());
    let one = || -> std::result::Result<(), String> {
        // Each thread makes graphics devices of its own.
        while let Some((part, lang)) = next() {
            let to = folder.join(lang.code());
            std::fs::create_dir_all(&to).map_err(|e| e.to_string())?;
            part(&to, lang).map_err(|e| e.to_string())?;
        }
        Ok(())
    };
    let made = std::fs::create_dir_all(folder).map_err(|e| e.to_string()).and_then(|()| {
        models(folder).and_then(|()| store(folder)).map_err(|e| e.to_string())?;
        std::thread::scope(|s| {
            let threads = [(); 3].map(|()| s.spawn(one));
            threads.into_iter().try_for_each(|t| t.join().unwrap_or_else(|_| Err("a film broke off".into())))
        })
    });
    match made {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            log::error!("the pictures cannot be made: {e}");
            ExitCode::FAILURE
        }
    }
}

/// The pictures of the devices in the settings, on nothing: one of each, and the gamepad in the other styles.
fn models(folder: &Path) -> Result<()> {
    let (gpu, look, cell) = (Gpu::new()?, dark(), CELL as usize);
    let all: Vec<_> = Kind::ALL.iter().map(|k| (*k, ModelStyle::Premium)).chain(STYLES[1..].iter().map(|s| (Kind::Gamepad, *s))).collect();
    let size = [cell * COLUMNS, cell * all.len().div_ceil(COLUMNS)];
    let mut sheet = vec![0u8; size[0] * size[1] * 4];
    for (i, (kind, style)) in all.into_iter().enumerate() {
        debug_assert_eq!(i, if style == ModelStyle::Premium { model_of(kind, style) } else { model_of(Kind::Gamepad, style) });
        let content = Content { title: String::new(), state: String::new(), level: None };
        let actor = Actor::new(&gpu, &Role { card: CardStyle::None, scale: cell as f32 / 140.0, ..role(kind, style, content) }, &look)?;
        actor.painter.paint(&gpu, &actor.canvas.target, Shot { time: FINAL, still: false, spin: 0.0 })?;
        let (r, drawn, wide) = (actor.painter.card_rect(), actor.canvas.pixels(&gpu)?, actor.canvas.size[0] as usize);
        for y in 0..cell {
            let from = ((r.top as usize + y) * wide + r.left as usize) * 4;
            let to = ((i / COLUMNS * cell + y) * size[0] + i % COLUMNS * cell) * 4;
            sheet[to..to + cell * 4].copy_from_slice(&drawn[from..from + cell * 4]);
        }
    }
    write_png(&crate::card::picture::straight(sheet), size.map(|v| v as u32), &folder.join("models.png"))
}

const NIGHT: Rgb = [24, 25, 36];

fn wallpaper(x: f32, y: f32) -> Rgb {
    let t = (x * 0.7 + y * 0.3).clamp(0.0, 1.0);
    let (a, b, c) = ([53.0, 88.0, 143.0], [106.0, 98.0, 168.0], [184.0, 118.0, 154.0]);
    [0, 1, 2].map(|i| if t < 0.55 { a[i] + (b[i] - a[i]) * t / 0.55 } else { b[i] + (c[i] - b[i]) * (t - 0.55) / 0.45 } as u8)
}

fn role(kind: Kind, style: ModelStyle, content: Content) -> Role {
    Role { kind, style, tone: None, card: CardStyle::Dark, size: CardSize::Compact, content, scale: 0.75 }
}

/// From one card to the next.
fn step(scale: f32) -> [i32; 2] {
    [(410.0 * scale) as i32 + 18, (140.0 * scale) as i32 + 18]
}

fn dark() -> Look {
    Look::of_windows(Some("dark"))
}

fn styled(style: ModelStyle) -> Settings {
    Settings { welcomed: true, model_style: style, ..Settings::default() }
}

/// The pictures of rustyfiles' add-on page. It draws them 180 pixels high and still, so they show devices, large, and hardly a word.
fn store(folder: &Path) -> Result<()> {
    let (gpu, look) = (Gpu::new()?, dark());
    let scale = 1.5;
    // The part of a card that the device takes up.
    let [w, h] = [(142.0 * scale) as usize, (140.0 * scale) as usize];
    let tile = |sheet: &mut Sheet, kind, style, at: [usize; 2]| -> Result<()> {
        let mut card = Sheet::new([w, h], |x, y| {
            let light = (1.0 - (x - 0.5).hypot(y - 0.5) * 1.5).clamp(0.0, 1.0);
            NIGHT.map(|c| c + (light * 26.0) as u8)
        });
        let content = Content { title: String::new(), state: String::new(), level: None };
        Actor::new(&gpu, &Role { card: CardStyle::None, scale, ..role(kind, style, content) }, &look)?.play(&gpu, &mut card, [0, 0], FINAL, 1.0)?;
        for (y, row) in card.pixels.chunks(w).enumerate() {
            let i = (at[1] + y) * sheet.size[0] + at[0];
            sheet.pixels[i..i + w].copy_from_slice(row);
        }
        Ok(())
    };
    let mut sheet = Sheet::new([w * 6, h * Kind::ALL.len().div_ceil(6)], |_, _| NIGHT);
    for (i, kind) in Kind::ALL.iter().enumerate() {
        tile(&mut sheet, *kind, ModelStyle::Premium, [i % 6 * w, i / 6 * h])?;
    }
    sheet.png(&folder.join("store-devices.png"))?;
    let mut sheet = Sheet::new([w * 4, h * 3], |_, _| NIGHT);
    for (y, kind) in [Kind::Gamepad, Kind::Buds, Kind::Headset].into_iter().enumerate() {
        for (x, style) in STYLES.into_iter().enumerate() {
            tile(&mut sheet, kind, style, [x * w, y * h])?;
        }
    }
    sheet.png(&folder.join("store-styles.png"))?;
    let mut sheet = Sheet::desktop([1000, 640], 0);
    for (i, (kind, card)) in [(Kind::Buds, CardStyle::Glass), (Kind::Gamepad, CardStyle::Light), (Kind::Usb, CardStyle::Glass)].into_iter().enumerate() {
        let content = example(kind, Lang::ENGLISH, false);
        let actor = Actor::new(&gpu, &Role { card, scale: 1.3, ..role(kind, ModelStyle::Premium, content) }, &look)?;
        let at = [50 + 184 * i as i32, 28 + 202 * i as i32];
        if let Some((glass, size)) = actor.glass(&sheet, at, 1.3, &look) {
            sheet.lay(&glass, size, at, 1.0);
        }
        actor.play(&gpu, &mut sheet, at, FINAL, 1.0)?;
    }
    sheet.png(&folder.join("store-cards.png"))
}

fn pictures(to: &Path, lang: Lang) -> Result<()> {
    let (gpu, look) = (Gpu::new()?, dark());
    let say = |kind| example(kind, lang, false);

    // All devices, in each style.
    for (style, name) in STYLES.into_iter().zip(STYLE_NAMES) {
        let [w, h] = step(0.75);
        let mut sheet = Sheet::new([(w * 3 + 18) as usize, (h * Kind::ALL.len().div_ceil(3) as i32 + 18) as usize], |_, _| NIGHT);
        for (i, kind) in Kind::ALL.iter().enumerate() {
            let at = [18 + i as i32 % 3 * w, 18 + i as i32 / 3 * h];
            Actor::new(&gpu, &role(*kind, style, say(*kind)), &look)?.play(&gpu, &mut sheet, at, FINAL, 1.0)?;
        }
        sheet.png(&to.join(format!("devices-{}.png", name.to_lowercase())))?;
    }

    // What came with 0.1.1: four above, three below.
    let new = [Kind::Monitor, Kind::Printer, Kind::Scanner, Kind::Drawing, Kind::Wheel, Kind::Wired, Kind::Sd];
    let [w, h] = Layout::new(CardSize::Large, false, 1.0).size.map(|v| (v * 0.62) as i32 + 18);
    let mut sheet = Sheet::desktop([(w * 4 + 30) as usize, (h * 2 + 30) as usize], 0);
    for (i, kind) in new.into_iter().enumerate() {
        let row = i as i32 / 4;
        let at = [24 + i as i32 % 4 * w + row * w / 2, 24 + row * h];
        let actor = Actor::new(&gpu, &Role { card: CardStyle::Glass, size: CardSize::Large, scale: 0.62, ..role(kind, ModelStyle::Premium, Content { level: None, ..say(kind) }) }, &look)?;
        if let Some((glass, size)) = actor.glass(&sheet, at, 0.62, &look) {
            sheet.lay(&glass, size, at, 1.0);
        }
        actor.play(&gpu, &mut sheet, at, FINAL, 1.0)?;
    }
    sheet.png(&to.join("new-devices.png"))?;

    // The backgrounds.
    let grounds = [(CardStyle::Glass, "Glass"), (CardStyle::Auto, "Automatic"), (CardStyle::Light, "Light"), (CardStyle::Dark, "Dark"), (CardStyle::Black, "Black"), (CardStyle::None, "None")];
    let [w, h] = step(0.9);
    let mut sheet = Sheet::desktop([(w * 2 + 30) as usize, (h * 3 + 30) as usize], 0);
    for (i, (card, name)) in grounds.into_iter().enumerate() {
        let content = Content { title: lang.t(name).into(), ..say(Kind::Gamepad) };
        let at = [24 + i as i32 % 2 * w, 24 + i as i32 / 2 * h];
        let actor = Actor::new(&gpu, &Role { card, scale: 0.9, ..role(Kind::Gamepad, ModelStyle::Premium, content) }, &look)?;
        if let Some((glass, size)) = actor.glass(&sheet, at, 0.9, &look) {
            sheet.lay(&glass, size, at, 1.0);
        }
        actor.play(&gpu, &mut sheet, at, FINAL, 1.0)?;
    }
    sheet.png(&to.join("backgrounds.png"))?;

    // The two sizes.
    let mut sheet = Sheet::new([890, 440], wallpaper);
    let large = Actor::new(&gpu, &Role { size: CardSize::Large, scale: 1.0, ..role(Kind::Headset, ModelStyle::Premium, say(Kind::Headset)) }, &look)?;
    let compact = Actor::new(&gpu, &Role { scale: 1.0, ..role(Kind::Headset, ModelStyle::Premium, say(Kind::Headset)) }, &look)?;
    compact.play(&gpu, &mut sheet, [32, 150], FINAL, 1.0)?;
    let tall = Layout::new(CardSize::Large, true, 1.0).size;
    large.play(&gpu, &mut sheet, [890 - 32 - tall[0] as i32, (440 - tall[1] as i32) / 2], FINAL, 1.0)?;
    sheet.png(&to.join("sizes.png"))?;

    // The settings, page by page, and the card's page with each style.
    let open = || Start { file: None, look: look.clone(), lang };
    for (page, detail, name) in [
        (Page::Place, false, "position"),
        (Page::Sounds, false, "sounds"),
        (Page::Kinds, true, "type"),
        (Page::Devices, true, "device"),
        (Page::Notices, false, "notices"),
        (Page::General, false, "general"),
        (Page::Help, false, "help"),
    ] {
        settings::picture(page, detail, open(), styled(ModelStyle::Premium), (settings::SIZE, 1.0, 0.0), &to.join(format!("settings-{name}.png")))?;
    }
    for (style, name) in STYLES.into_iter().zip(STYLE_NAMES) {
        settings::picture(Page::Card, false, open(), styled(style), (settings::SIZE, 1.0, 0.0), &to.join(format!("settings-{}.png", name.to_lowercase())))?;
    }
    settings::picture(Page::Card, false, open(), Settings::default(), (settings::SIZE, 1.0, 0.0), &to.join("introduction.png"))?;

    Ok(())
}

/// Cards that come and go, as on the screen.
fn film_of_cards(to: &Path, lang: Lang) -> Result<()> {
    let (gpu, look) = (Gpu::new()?, dark());
    let mut film = Vec::new();
    let (scale, size, bar) = (0.95, [640, 300], 32);
    let empty = Sheet::desktop(size, bar);
    let [w, h] = [410.0 * scale, 140.0 * scale].map(|v| v as i32);
    let place = [size[0] as i32 - w - 18, (size[1] - bar) as i32 - h - 16];
    for kind in [Kind::Buds, Kind::Gamepad, Kind::Usb, Kind::Keyboard, Kind::Phone] {
        let content = example(kind, lang, false);
        let actor = Actor::new(&gpu, &Role { scale, card: CardStyle::Glass, ..role(kind, ModelStyle::Premium, content) }, &look)?;
        let glass = actor.glass(&empty, place, scale, &look);
        let last = 3.3;
        for i in 0..(last / STEP) as u32 {
            let now = i as f32 * STEP;
            // As the card's own spring does it: quickly there, and softly to rest.
            let come = 1.0 - (1.0 + 14.0 * now) * (-14.0 * now).exp();
            let go = ((last - now - 0.06) / 0.3).clamp(0.0, 1.0);
            let here = come * go * (2.0 - go);
            let mut sheet = empty.clone();
            let at = [place[0], place[1] + ((1.0 - here) * 70.0) as i32];
            if let Some((glass, size)) = &glass {
                sheet.lay(glass, *size, at, here.min(1.0));
            }
            actor.play(&gpu, &mut sheet, at, model_time(now), here.min(1.0))?;
            // It comes from behind the taskbar.
            let below = (size[1] - bar) * size[0];
            sheet.pixels[below..].copy_from_slice(&empty.pixels[below..]);
            film.push(sheet);
        }
    }
    gif(&film, &to.join("cards.gif"));

    Ok(())
}

/// The four styles beside each other, with one device after the other.
fn film_of_styles(to: &Path, lang: Lang) -> Result<()> {
    let (gpu, look) = (Gpu::new()?, dark());
    let mut film = Vec::new();
    let scale = 0.95;
    let [w, h] = step(scale);
    let abouts = ["Real materials", "Like an old console", "Soft and matte", "Lines of light"];
    for kind in [Kind::Gamepad, Kind::Buds, Kind::Headset, Kind::Keyboard] {
        let actors = STYLES.into_iter().enumerate().map(|(i, style)| {
            let content = Content { title: lang.t(STYLE_NAMES[i]).into(), state: lang.t(abouts[i]).into(), ..example(kind, lang, false) };
            Actor::new(&gpu, &Role { scale, ..role(kind, style, content) }, &look)
        });
        let actors = actors.collect::<Result<Vec<_>>>()?;
        for i in 0..(3.6 / STEP) as u32 {
            let mut sheet = Sheet::new([(w * 2 + 22) as usize, (h * 2 + 22) as usize], |_, _| NIGHT);
            for (k, a) in actors.iter().enumerate() {
                a.play(&gpu, &mut sheet, [20 + k as i32 % 2 * w, 18 + k as i32 / 2 * h], model_time(i as f32 * STEP), 1.0)?;
            }
            film.push(sheet);
        }
    }
    gif(&film, &to.join("styles.gif"));

    Ok(())
}

/// Somebody goes through the styles in the settings.
fn film_of_settings(to: &Path, lang: Lang) -> Result<()> {
    let mut film = Vec::new();
    // The styles are reached by the wheel.
    let (style, ground) = (|i: usize| [330.0 + 163.0 * i as f32, 462.0], |i: usize| [360.0 + 217.0 * (i % 3) as f32, 505.0 + 122.0 * (i / 3) as f32]);
    let clicks = [
        (1.8, [466.0, 108.0], None),
        (4.2, ground(2), None),
        (5.8, ground(4), None),
        (7.2, ground(1), None),
        (8.8, style(1), Some(420.0)),
        (9.8, style(1), None),
        (12.2, style(2), None),
        (14.6, style(3), None),
        (17.0, style(0), None),
    ];
    settings::film(Start { file: None, look: dark(), lang }, styled(ModelStyle::Premium), (0.85, (19.0 / STEP) as u32, STEP), &clicks, |drawn, size| {
        let mut sheet = Sheet::new(size.map(|v| v as usize), |_, _| [0; 3]);
        sheet.lay(&drawn, size, [0, 0], 1.0);
        film.push(sheet);
    })?;
    gif(&film, &to.join("settings.gif"));
    Ok(())
}

/// Colours are told apart in this many steps when the nearest one of the palette is looked for.
fn coarse([r, g, b]: Rgb) -> usize {
    (r as usize >> 2) << 12 | (g as usize >> 2) << 6 | b as usize >> 2
}

/// Up to 255 colours: the most frequent ones as they are, the others by halving the space they take up.
fn palette(film: &[Sheet]) -> Vec<Rgb> {
    let mut count: HashMap<Rgb, u32> = HashMap::new();
    for s in film.iter().step_by((film.len() / 40).max(1)) {
        for p in &s.pixels {
            *count.entry(*p).or_default() += 1;
        }
    }
    let mut all: Vec<(Rgb, u32)> = count.into_iter().collect();
    all.sort_by_key(|(c, n)| (std::cmp::Reverse(*n), *c));
    let rest = all.split_off(all.len().min(24));
    let mut out: Vec<Rgb> = all.into_iter().map(|c| c.0).collect();
    let mut boxes = vec![rest];
    let spread = |b: &[(Rgb, u32)], c: usize| b.iter().map(|p| p.0[c]).max().unwrap_or(0) - b.iter().map(|p| p.0[c]).min().unwrap_or(0);
    while boxes.len() + out.len() < 255 {
        // The box in which most is wrong is divided next.
        let worth = |b: &[(Rgb, u32)]| {
            let widest = (0..3).map(|c| spread(b, c)).max().unwrap_or(0) as f64;
            widest * widest * (b.iter().map(|p| p.1 as f64).sum::<f64>()).sqrt()
        };
        let Some(i) = (0..boxes.len()).max_by(|a, b| worth(&boxes[*a]).total_cmp(&worth(&boxes[*b]))) else { break };
        let mut one = boxes.swap_remove(i);
        if one.len() < 2 {
            boxes.push(one);
            break;
        }
        let c = (0..3).max_by_key(|c| spread(&one, *c)).unwrap_or(0);
        one.sort_by_key(|p| p.0[c]);
        let half = one.iter().map(|p| p.1 as u64).sum::<u64>() / 2;
        let mut sum = 0;
        let at = one.iter().position(|p| { sum += p.1 as u64; sum > half }).unwrap_or(0).clamp(1, one.len() - 1);
        let other = one.split_off(at);
        boxes.extend([one, other]);
    }
    for b in boxes.iter().filter(|b| !b.is_empty()) {
        let n = b.iter().map(|p| p.1 as u64).sum::<u64>().max(1);
        out.push([0, 1, 2].map(|c| (b.iter().map(|p| p.0[c] as u64 * p.1 as u64).sum::<u64>() / n) as u8));
    }
    out
}

const NOTHING_NEW: u8 = 255;

fn gif(film: &[Sheet], to: &Path) {
    let Some(first) = film.first() else { return };
    let [w, h] = first.size;
    let colors = palette(film);
    let mut nearest = vec![u8::MAX; 1 << 18];
    let exact: HashMap<Rgb, u8> = colors.iter().enumerate().map(|(i, c)| (*c, i as u8)).collect();
    // Neighbours are rounded differently: without it a soft sky has steps.
    const GRAIN: [i16; 16] = [-7, 1, -5, 3, 5, -3, 7, -1, -4, 4, -6, 2, 8, 0, 6, -2];
    let mut find = |p: Rgb, x: usize, y: usize| {
        if let Some(i) = exact.get(&p) {
            return *i;
        }
        let p = p.map(|c| (c as i16 + GRAIN[y % 4 * 4 + x % 4]).clamp(0, 255) as u8);
        let known = &mut nearest[coarse(p)];
        if *known == u8::MAX {
            let far = |c: &Rgb| (0..3).map(|i| (c[i] as i32 - p[i] as i32).pow(2) * [3, 6, 1][i]).sum::<i32>();
            *known = (0..colors.len()).min_by_key(|i| far(&colors[*i])).unwrap_or(0) as u8;
        }
        *known
    };
    let mut out = b"GIF89a".to_vec();
    let word = |v: usize| (v as u16).to_le_bytes();
    out.extend([word(w), word(h)].concat());
    // A palette of 256 colours for all pictures; again and again, for ever.
    out.extend([0xf7, 0, 0]);
    out.extend((0..256).flat_map(|i| colors.get(i).copied().unwrap_or_default()));
    out.extend(b"\x21\xff\x0bNETSCAPE2.0\x03\x01\x00\x00\x00");
    let mut last: Vec<u8> = vec![];
    for s in film {
        let now: Vec<u8> = s.pixels.iter().enumerate().map(|(i, p)| find(*p, i % w, i / w)).collect();
        let new = |i: usize| last.is_empty() || last[i] != now[i];
        let rows: Vec<usize> = (0..h).filter(|y| (0..w).any(|x| new(y * w + x))).collect();
        let (top, bottom) = (rows.first().copied().unwrap_or(0), rows.last().copied().unwrap_or(0));
        let columns: Vec<usize> = (0..w).filter(|x| (top..=bottom).any(|y| new(y * w + x))).collect();
        let (left, right) = (columns.first().copied().unwrap_or(0), columns.last().copied().unwrap_or(0));
        let changed: Vec<u8> = (top..=bottom).flat_map(|y| (left..=right).map(move |x| y * w + x)).map(|i| if new(i) { now[i] } else { NOTHING_NEW }).collect();
        out.extend([0x21, 0xf9, 4, 0b101]);
        out.extend(DELAY.to_le_bytes());
        out.extend([NOTHING_NEW, 0, 0x2c]);
        out.extend([word(left), word(top), word(right - left + 1), word(bottom - top + 1)].concat());
        out.extend([0, 8]);
        for part in lzw(&changed).chunks(255) {
            out.push(part.len() as u8);
            out.extend(part);
        }
        out.push(0);
        last = now;
    }
    out.push(0x3b);
    if let Err(e) = std::fs::write(to, out) {
        log::error!("{}: {e}", to.display());
    }
}

/// GIF's compression, for symbols of 8 bits.
fn lzw(of: &[u8]) -> Vec<u8> {
    const CLEAR: u16 = 256;
    let (mut out, mut held, mut bits) = (vec![], 0u32, 0);
    let mut put = |code: u16, width: u32| {
        held |= (code as u32) << bits;
        bits += width;
        while bits >= 8 {
            out.push(held as u8);
            held >>= 8;
            bits -= 8;
        }
    };
    let (mut words, mut next, mut width) = (HashMap::<(u16, u8), u16>::new(), 258u16, 9);
    put(CLEAR, width);
    let mut before: Option<u16> = None;
    for &s in of {
        let Some(b) = before else {
            before = Some(s as u16);
            continue;
        };
        if let Some(known) = words.get(&(b, s)) {
            before = Some(*known);
            continue;
        }
        put(b, width);
        if next < 4096 {
            words.insert((b, s), next);
            // The reader is one word behind: it needs the wider codes one later.
            if next == 1 << width {
                width += 1;
            }
            next += 1;
        } else {
            put(CLEAR, width);
            words.clear();
            (next, width) = (258, 9);
        }
        before = Some(s as u16);
    }
    if let Some(b) = before {
        put(b, width);
        // The reader has learnt one more word by now.
        if next == 1 << width && width < 12 {
            width += 1;
        }
    }
    put(257, width);
    put(0, 7);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reader as the browsers have it.
    fn unlzw(data: &[u8]) -> Vec<u8> {
        let (mut out, mut at, mut width) = (vec![], 0usize, 9);
        let mut words: Vec<Vec<u8>> = vec![];
        let mut last: Option<Vec<u8>> = None;
        loop {
            let code = (0..width).fold(0usize, |c, i| c | ((data[(at + i) / 8] >> ((at + i) % 8) & 1) as usize) << i);
            at += width;
            match code {
                256 => {
                    words = (0..258).map(|i| vec![i as u8]).collect();
                    (width, last) = (9, None);
                }
                257 => return out,
                _ => {
                    let word = words.get(code).cloned().unwrap_or_else(|| { let l = last.clone().unwrap(); [l.clone(), vec![l[0]]].concat() });
                    if let Some(l) = last.filter(|_| words.len() < 4096) {
                        words.push([l, vec![word[0]]].concat());
                        if words.len() == 1 << width && width < 12 {
                            width += 1;
                        }
                    }
                    out.extend(&word);
                    last = Some(word);
                }
            }
        }
    }

    #[test]
    fn what_is_compressed_can_be_read_again() {
        let mut seed = 7u32;
        let mut noise = |n: u32| { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); ((seed >> 16) % n) as u8 };
        for (len, colors) in [(1, 1), (2, 1), (300, 2), (5000, 3), (60000, 7), (60000, 256), (200000, 40)] {
            let data: Vec<u8> = (0..len).map(|_| noise(colors)).collect();
            assert!(unlzw(&lzw(&data)) == data, "{len} of {colors}");
        }
    }
}
