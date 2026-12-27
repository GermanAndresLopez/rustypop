//! What the settings say and change, page by page.

use std::path::PathBuf;

use super::preview::Spec;
use super::ui::{BODY, HEAD, Id, SMALL, STRONG, TITLE, Type, Ui, id};
use crate::autostart;
use crate::card::models::{Finish, Kind};
use crate::card::place::{self, Rect};
use crate::card::{Area, Layout};
use crate::cards;
use crate::config::{CardSize, CardStyle, Choice, FrameRate, ModelStyle, MonitorChoice, Position, Settings, Sound, Tone};
use crate::devices::{Device, Seen};
use crate::lang::{Lang, Texts};
use crate::look::{Color, Look};
use crate::sound::Player;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Card,
    Place,
    Sounds,
    Kinds,
    Devices,
    General,
}

impl Page {
    pub const ALL: [Page; 6] = [Page::Card, Page::Place, Page::Sounds, Page::Kinds, Page::Devices, Page::General];

    /// For `--page`.
    pub fn named(name: &str) -> Option<Page> {
        let names = ["card", "place", "sounds", "kinds", "devices", "general"];
        names.iter().position(|n| *n == name).map(|i| Page::ALL[i])
    }
}

/// A page behind a page: one kind of device, or one device.
#[derive(Clone, Debug, PartialEq)]
pub enum Detail {
    Kind(Kind),
    /// By its fingerprint.
    Device(String),
}

/// What the main thread is asked for.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Ask {
    Demo(Kind, Option<String>),
    Place,
}

/// What the window knows and changes.
pub struct Model {
    pub settings: Settings,
    pub file: Option<PathBuf>,
    pub look: Look,
    pub lang: Lang,
    pub page: Page,
    pub detail: Option<Detail>,
    /// The device in the preview.
    pub shown: Kind,
    pub seen: Vec<Seen>,
    pub autostart: bool,
    /// The very first start.
    pub welcome: bool,
    pub player: Player,
    /// Something is not saved yet.
    pub dirty: bool,
    /// The last saving did not work.
    pub failed: bool,
    /// The preview shall play.
    pub replay: bool,
    /// Where the field for a device's name is, while there is one.
    pub field: Option<Area>,
    pub ask: Option<Ask>,
    /// The main monitor's work area in logical pixels.
    pub work: [f32; 2],
}

pub const SIDE: f32 = 214.0;
const TOP: f32 = 78.0;
const STAGE: f32 = 206.0;
pub const FIELD: &str = "name field";

/// Windows' icon font has a sign for each.
fn sign(kind: Kind) -> &'static str {
    match kind {
        Kind::Buds => "\u{e7f6}",
        Kind::Headset => "\u{e95b}",
        Kind::Speaker => "\u{e7f5}",
        Kind::Microphone => "\u{e720}",
        Kind::Phone => "\u{e8ea}",
        Kind::Tablet => "\u{e70a}",
        Kind::Watch => "\u{e916}",
        Kind::Keyboard => "\u{e765}",
        Kind::Mouse => "\u{e962}",
        Kind::Gamepad => "\u{e7fc}",
        Kind::Pen => "\u{edc6}",
        Kind::Usb => "\u{e88e}",
        Kind::Ssd => "\u{eda2}",
        Kind::Webcam => "\u{e8b8}",
        Kind::Generic => "\u{e772}",
    }
}

const SOUNDS: [Sound; 11] =
    [Sound::Auto, Sound::Clay, Sound::Chime, Sound::Glass, Sound::Marimba, Sound::Harp, Sound::Drops, Sound::Soft, Sound::Retro, Sound::Hologram, Sound::None];
const STYLES: [ModelStyle; 4] = [ModelStyle::Premium, ModelStyle::Retro, ModelStyle::Clay, ModelStyle::Hologram];
const DURATIONS: [u32; 8] = [3, 5, 8, 10, 15, 30, 60, 0];

fn rgb(v: u32) -> Color {
    Color { r: (v >> 16) as u8, g: (v >> 8) as u8, b: v as u8, a: 255 }
}

impl Model {
    pub fn t(&self, en: &'static str, es: &'static str) -> &'static str {
        if self.lang == Lang::Es { es } else { en }
    }

    fn texts(&self) -> &'static Texts {
        self.lang.texts()
    }

    fn changed(&mut self) {
        (self.dirty, self.replay) = (true, true);
    }

    /// Writes the settings when they were changed and nothing is being dragged any more.
    pub fn save(&mut self) {
        if !std::mem::take(&mut self.dirty) {
            return;
        }
        self.settings.kinds.retain(|_, c| *c != Choice::default());
        self.settings.devices.retain(|_, c| *c != Choice::default());
        if let Some(file) = &self.file {
            let saved = self.settings.save(file);
            self.failed = saved.is_err();
            if let Err(e) = saved {
                log::error!("the settings cannot be saved: {e}");
            }
        }
    }

    pub fn go(&mut self, page: Page) {
        (self.page, self.detail) = (page, None);
    }

    fn open(&mut self, detail: Detail) {
        (self.detail, self.replay) = (Some(detail), true);
    }

    /// Everything seen now, and the devices with choices of their own that are not here.
    fn devices(&self) -> Vec<Seen> {
        let mut all = self.seen.clone();
        for (key, c) in &self.settings.devices {
            if !all.iter().any(|s| s.device.key == *key) {
                let kind = c.kind.as_deref().and_then(Kind::named).unwrap_or(Kind::Generic);
                all.push(Seen { connected: false, device: Device { key: key.clone(), kind, ..Device::default() } });
            }
        }
        all.sort_by_key(|s| (!s.connected, self.name(&s.device).to_lowercase()));
        all
    }

    fn device(&self, key: &str) -> Device {
        self.devices().into_iter().find(|s| s.device.key == key).map_or_else(|| Device { key: key.into(), ..Device::default() }, |s| s.device)
    }

    fn kind(&self, d: &Device) -> Kind {
        self.settings.devices.get(&d.key).and_then(|c| c.kind.as_deref()).and_then(Kind::named).unwrap_or(d.kind)
    }

    /// The user's name for it, or its own, or what it is.
    pub fn name(&self, d: &Device) -> String {
        let own = self.settings.devices.get(&d.key).and_then(|c| c.name.clone());
        own.or_else(|| d.volume.as_ref().map(|v| v.label.clone()).filter(|l| !l.is_empty())).or_else(|| d.name.clone()).unwrap_or_else(|| self.texts().name(self.kind(d)).into())
    }

    /// The name that is being changed.
    pub fn field_text(&self) -> String {
        match &self.detail {
            Some(Detail::Device(key)) => self.name(&self.device(key)),
            _ => String::new(),
        }
    }

    pub fn rename(&mut self, text: &str) {
        let Some(Detail::Device(key)) = self.detail.clone() else { return };
        let text = text.trim();
        let choice = self.settings.devices.entry(key.clone()).or_default();
        choice.name = None;
        // Its own name need not be remembered.
        if !text.is_empty() && self.name(&self.device(&key)) != text {
            self.settings.devices.entry(key).or_default().name = Some(text.chars().take(60).collect());
        }
        self.dirty = true;
    }

    fn choice(&mut self) -> Option<&mut Choice> {
        Some(match self.detail.clone()? {
            Detail::Kind(k) => self.settings.kinds.entry(k.id().into()).or_default(),
            Detail::Device(key) => self.settings.devices.entry(key).or_default(),
        })
    }

    /// Kind and device of the preview.
    fn subject(&self) -> (Kind, Option<String>) {
        match &self.detail {
            Some(Detail::Kind(k)) => (*k, None),
            Some(Detail::Device(key)) => (self.kind(&self.device(key)), Some(key.clone())),
            None => (self.shown, None),
        }
    }

    /// The card to preview, on the pages that have one.
    pub fn spec(&self) -> Option<Spec> {
        if self.stage().is_none() || self.page == Page::Place {
            return None;
        }
        let (kind, key) = self.subject();
        // A device shows its own choices; the general pages show what holds for all.
        let (model_style, tone) = if self.detail.is_some() {
            let c = self.settings.chosen(kind.id(), key.as_deref());
            (c.model_style, c.tone)
        } else {
            (self.settings.model_style, None)
        };
        // A real device says only what is known about it.
        let content = match &key {
            Some(key) => {
                let d = self.device(key);
                cards::arrival(&d, Some(&self.name(&d)), self.texts())
            }
            None => cards::example(kind, self.texts(), false),
        };
        Some(Spec { kind, model_style, tone, card_style: self.settings.card_style, size: self.settings.card_size, content })
    }

    /// The height of the stage above the page.
    fn stage(&self) -> Option<f32> {
        (self.detail.is_some() || matches!(self.page, Page::Card | Page::Place | Page::Sounds)).then_some(STAGE)
    }

    pub fn stage_area(&self, size: [f32; 2]) -> Option<Area> {
        self.stage().map(|h| [SIDE + 24.0, TOP, size[0] - SIDE - 48.0, h])
    }

    fn page_name(&self, page: Page) -> (&'static str, &'static str) {
        match page {
            Page::Card => ("\u{e790}", self.t("Card", "Tarjeta")),
            Page::Place => ("\u{e7f4}", self.t("Position", "Posición")),
            Page::Sounds => ("\u{e767}", self.t("Sounds", "Sonidos")),
            Page::Kinds => ("\u{e772}", self.t("Device types", "Tipos de aparato")),
            Page::Devices => ("\u{e702}", self.t("My devices", "Mis dispositivos")),
            Page::General => ("\u{e713}", self.t("General", "General")),
        }
    }
}

/// The whole window. The stage of a preview is left to `stage`, which draws it.
pub fn window(ui: &mut Ui, m: &mut Model, size: [f32; 2], stage: impl FnOnce(&mut Ui, Area)) {
    m.field = None;
    side(ui, m, size);
    header(ui, m, size);
    let top = match m.stage_area(size) {
        Some(a) => {
            if m.page == Page::Place && m.detail.is_none() {
                pad(ui, m, a);
            } else {
                stage(ui, a);
                around_stage(ui, m, a);
            }
            a[1] + a[3] + 12.0
        }
        None => TOP - 8.0,
    };
    ui.scrolling([SIDE, top, size[0] - SIDE, size[1] - top], |ui| {
        if m.failed {
            let text = m.t("Your changes could not be saved. Is the disk full or the file open somewhere else?", "No se pudieron guardar los cambios. ¿El disco está lleno o el archivo está abierto en otro programa?");
            let c = ui.colors.danger;
            ui.group("", |ui| {
                let a = ui.row(text, "", [18.0; 2]);
                ui.label("\u{e7ba}", Type::sign(16), a, c);
            });
        }
        match m.detail.clone() {
            Some(d) => detail(ui, m, &d),
            None => match m.page {
                Page::Card => card(ui, m),
                Page::Place => position(ui, m),
                Page::Sounds => sounds(ui, m),
                Page::Kinds => kinds(ui, m),
                Page::Devices => devices(ui, m),
                Page::General => general(ui, m),
            },
        }
    });
}

fn side(ui: &mut Ui, m: &mut Model, size: [f32; 2]) {
    let c = ui.colors;
    ui.fill([0.0, 0.0, SIDE, size[1]], 0.0, c.side, 1.0);
    ui.text("RustyPop", HEAD, 24.0, 28.0, SIDE - 40.0, c.text);
    let h = 38.0 * ui.text_scale.max(1.0);
    let mut new = None;
    // One stop for the Tab key: the arrows go through the pages.
    let whole = id("pages");
    let nav = [12.0, 66.0, SIDE - 24.0, h * 6.0 + 20.0];
    let at = Page::ALL.iter().position(|p| *p == m.page).unwrap_or(0);
    let slide = ui.anim(id("page mark"), at as f32, 0.28);
    ui.fill([nav[0], nav[1] + slide * (h + 4.0), nav[2], h], 9.0, c.control, 1.0);
    ui.fill([nav[0], nav[1] + slide * (h + 4.0) + h / 2.0 - 8.0, 3.0, 16.0], 1.5, c.accent, 1.0);
    for (i, page) in Page::ALL.iter().enumerate() {
        let a = [nav[0], nav[1] + i as f32 * (h + 4.0), nav[2], h];
        let t = ui.touch(id((whole, i)), a, false);
        if t.over && i != at {
            ui.fill(a, 9.0, c.control, if t.held { 0.9 } else { 0.5 });
        }
        let (glyph, name) = m.page_name(*page);
        ui.label(glyph, Type::sign(17), [a[0] + 10.0, a[1], 24.0, h], if i == at { c.accent } else { c.text });
        ui.label(name, BODY, [a[0] + 44.0, a[1], a[2] - 50.0, h], c.text);
        // Choosing a page answers to the press itself.
        if t.held && ui.pressed() {
            new = Some(*page);
            ui.focus = Some(whole);
        }
    }
    let t = ui.touch(whole, [nav[0], nav[1] + at as f32 * (h + 4.0), nav[2], h], true);
    ui.ring(t.focused, [nav[0], nav[1] + at as f32 * (h + 4.0), nav[2], h], 9.0);
    if let Some(way) = ui.arrow(t.focused) {
        new = Some(Page::ALL[(at as i32 + way).rem_euclid(6) as usize]);
    }
    if let Some(page) = new {
        m.go(page);
        ui.rewind();
        ui.again = true;
    }
}

fn header(ui: &mut Ui, m: &mut Model, size: [f32; 2]) {
    let mut x = SIDE + 28.0;
    let c = ui.colors;
    if m.detail.is_some() {
        let a = [SIDE + 20.0, 26.0, 36.0, 36.0];
        let t = ui.touch(id("back"), a, true);
        ui.fill(a, 18.0, c.control, if t.held { 1.6 } else if t.over { 1.2 } else { 0.7 });
        ui.label("\u{e72b}", Type::sign(14), a, c.text);
        ui.ring(t.focused, a, 18.0);
        if t.clicked {
            m.detail = None;
            ui.rewind();
        }
        x = a[0] + 50.0;
    }
    let name = match &m.detail {
        Some(Detail::Kind(k)) => m.texts().name(*k).to_string(),
        Some(Detail::Device(key)) => m.name(&m.device(key)),
        None => m.page_name(m.page).1.into(),
    };
    let show = m.t("Show it on the screen", "Ver en la pantalla");
    let button = m.stage().map(|_| ui.button_size(show));
    let room = size[0] - x - 24.0 - button.map_or(0.0, |b| b[0] + 16.0);
    ui.label(&name, TITLE, [x, 22.0, room, 44.0], c.text);
    if let Some(b) = button
        && ui.button("show", show, [size[0] - 24.0 - b[0], 44.0 - b[1] / 2.0, b[0], b[1]], false)
    {
        let (kind, key) = m.subject();
        m.ask = Some(Ask::Demo(kind, key));
    }
}

/// The arrows that go through the devices of the preview.
fn around_stage(ui: &mut Ui, m: &mut Model, a: Area) {
    let white = rgb(0xffffff);
    let middle = [a[0] + 56.0, a[1], a[2] - 112.0, a[3]];
    if ui.touch(id("replay"), middle, false).clicked {
        m.replay = true;
    }
    if m.detail.is_some() {
        return;
    }
    for (glyph, x, way) in [("\u{e76b}", a[0] + 12.0, -1), ("\u{e76c}", a[0] + a[2] - 46.0, 1)] {
        let b = [x, a[1] + a[3] / 2.0 - 17.0, 34.0, 34.0];
        let t = ui.touch(id(("stage", way)), b, true);
        ui.fill(b, 17.0, white, if t.held { 0.42 } else if t.over { 0.32 } else { 0.2 });
        ui.label(glyph, Type::sign(13), b, white);
        ui.ring(t.focused, b, 17.0);
        if t.clicked {
            let at = Kind::ALL.iter().position(|k| *k == m.shown).unwrap_or(0) as i32;
            (m.shown, m.replay) = (Kind::ALL[(at + way).rem_euclid(Kind::ALL.len() as i32) as usize], true);
        }
    }
}

fn card(ui: &mut Ui, m: &mut Model) {
    if m.welcome {
        let (title, about) = (
            m.t("Welcome! Connect something, or see it now", "¡Bienvenido! Conecta algo, o míralo ya"),
            m.t("RustyPop waits beside the clock. When a device connects, its card appears for a few seconds.", "RustyPop espera junto al reloj. Cuando se conecta un aparato, su tarjeta aparece unos segundos."),
        );
        ui.group("", |ui| {
            let see = m.t("See a demo", "Ver demo");
            let size = ui.button_size(see);
            let a = ui.row(title, about, size);
            if ui.button("welcome", see, a, true) {
                m.ask = Some(Ask::Demo(Kind::Buds, None));
            }
        });
    }
    ui.group(m.t("Background", "Fondo"), |ui| {
        const ALL: [CardStyle; 6] = [CardStyle::Auto, CardStyle::Glass, CardStyle::Light, CardStyle::Dark, CardStyle::Black, CardStyle::None];
        let names = [m.t("Automatic", "Automático"), m.t("Glass", "Cristal"), m.t("Light", "Claro"), m.t("Dark", "Oscuro"), m.t("Black", "Negro"), m.t("None", "Sin fondo")];
        ui.row(m.t("What the card stands on", "Sobre qué se apoya la tarjeta"), m.t("Automatic follows the theme of rustyfiles or Windows.", "Automático sigue el tema de rustyfiles o de Windows."), [0.0; 2]);
        let at = ALL.iter().position(|s| *s == m.settings.card_style);
        let auto = if m.look.theme == crate::look::Theme::Light { 0xffffff } else { 0x1c1c20 };
        let new = ui.tiles("card style", 6, 6, 86.0, at, |ui, i, a| {
            let s = [a[0] + a[2] / 2.0 - 25.0, a[1] + 16.0, 50.0, 30.0];
            let c = ui.colors;
            match ALL[i] {
                CardStyle::Auto => ui.fill(s, 9.0, rgb(auto), 1.0),
                CardStyle::Glass => {
                    ui.fill(s, 9.0, rgb(0x8fb4ff), 0.45);
                    ui.fill([s[0] + 4.0, s[1] + 3.0, s[2] - 8.0, 8.0], 4.0, rgb(0xffffff), 0.35);
                }
                CardStyle::Light => ui.fill(s, 9.0, rgb(0xffffff), 1.0),
                CardStyle::Dark => ui.fill(s, 9.0, rgb(0x2c2c32), 1.0),
                CardStyle::Black => ui.fill(s, 9.0, rgb(0), 1.0),
                CardStyle::None => {}
            }
            ui.outline(s, 9.0, 1.0, c.text, 0.25);
            ui.dot(s[0] + 14.0, s[1] + 15.0, 6.0, c.accent, 1.0);
            let ink = match ALL[i] {
                CardStyle::Light => rgb(0x1b1b1f),
                CardStyle::Auto if auto == 0xffffff => rgb(0x1b1b1f),
                CardStyle::None => c.text,
                _ => rgb(0xffffff),
            };
            ui.fill([s[0] + 26.0, s[1] + 10.0, 16.0, 3.0], 1.5, ink, 0.9);
            ui.fill([s[0] + 26.0, s[1] + 17.0, 11.0, 3.0], 1.5, ink, 0.5);
            ui.label(names[i], SMALL.centered(), [a[0] + 2.0, a[1] + 54.0, a[2] - 4.0, 22.0], c.text);
        });
        if let Some(i) = new {
            m.settings.card_style = ALL[i];
            m.changed();
        }
    });
    ui.group(m.t("Device", "Aparato"), |ui| {
        ui.row(m.t("How the 3D device is drawn", "Cómo se dibuja el aparato en 3D"), m.t("For all of them. Each type and each device can have its own.", "Para todos. Cada tipo y cada aparato puede tener el suyo."), [0.0; 2]);
        let at = STYLES.iter().position(|s| *s == m.settings.model_style);
        let about = [m.t("Real materials", "Materiales reales"), m.t("Like an old console", "Como consola antigua"), m.t("Soft and matte", "Suave y mate"), m.t("Lines of light", "Líneas de luz")];
        let names = style_names(m);
        let new = ui.tiles("model style", 4, 4, 58.0, at, |ui, i, a| {
            let c = ui.colors;
            ui.label(names[i], STRONG.centered(), [a[0], a[1] + 9.0, a[2], 20.0], c.text);
            ui.label(about[i], SMALL.centered(), [a[0] + 4.0, a[1] + 29.0, a[2] - 8.0, 20.0], c.soft);
        });
        if let Some(i) = new {
            m.settings.model_style = STYLES[i];
            m.changed();
        }
    });
    ui.group(m.t("Size", "Tamaño"), |ui| {
        let names = [m.t("Compact", "Compacta"), m.t("Large", "Grande")];
        ui.row(m.t("Shape", "Forma"), m.t("Compact is a strip; large shows the device above its name.", "La compacta es una franja; la grande muestra el aparato encima del nombre."), [0.0; 2]);
        if let Some(i) = ui.chips("size", &names, Some((m.settings.card_size == CardSize::Large) as usize)) {
            m.settings.card_size = [CardSize::Compact, CardSize::Large][i];
            m.changed();
        }
        let a = ui.row(m.t("Scale", "Escala"), &format!("{} %", m.settings.card_scale), [260.0, 28.0]);
        if let Some(v) = ui.slider("scale", a, (m.settings.card_scale as f32 - 70.0) / 90.0, 5.0 / 90.0) {
            // In steps of five, so that a round number is easy to meet.
            let v = 70 + (v * 18.0).round() as u32 * 5;
            if v != m.settings.card_scale {
                (m.settings.card_scale, m.dirty) = (v, true);
            }
        }
    });
    ui.group(m.t("Time", "Tiempo"), |ui| {
        ui.row(m.t("How long it stays", "Cuánto se queda"), m.t("It never leaves while the mouse is on it. A click opens the device's settings or the drive.", "No se va mientras el ratón está encima. Un clic abre los ajustes del aparato o la unidad."), [0.0; 2]);
        let names: Vec<String> = DURATIONS.iter().map(|s| if *s == 0 { m.t("Until I close it", "Hasta que la cierre").into() } else { format!("{s} s") }).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        if let Some(i) = ui.chips("duration", &names, DURATIONS.iter().position(|s| *s == m.settings.duration_seconds)) {
            (m.settings.duration_seconds, m.dirty) = (DURATIONS[i], true);
        }
    });
}

const PLACES: [Position; 6] = [Position::TopLeft, Position::TopCenter, Position::TopRight, Position::BottomLeft, Position::BottomCenter, Position::BottomRight];

fn place_name(m: &Model) -> &'static str {
    match m.settings.position {
        Position::TopLeft => m.t("Top left", "Arriba a la izquierda"),
        Position::TopCenter => m.t("Top center", "Arriba al centro"),
        Position::TopRight => m.t("Top right", "Arriba a la derecha"),
        Position::BottomLeft => m.t("Bottom left", "Abajo a la izquierda"),
        Position::BottomCenter => m.t("Bottom center", "Abajo al centro"),
        Position::BottomRight => m.t("Bottom right", "Abajo a la derecha"),
        Position::Custom => m.t("Your own place", "Tu propia posición"),
    }
}

/// A small screen on which the card can be put down with the hand.
fn pad(ui: &mut Ui, m: &mut Model, a: Area) {
    let c = ui.colors;
    let k = ((a[3] - 14.0) / m.work[1]).min(a[2] / m.work[0]);
    let (w, h) = (m.work[0] * k, m.work[1] * k);
    let screen = [a[0] + (a[2] - w) / 2.0, a[1] + 4.0, w, h];
    ui.fill([screen[0] - 5.0, screen[1] - 5.0, w + 10.0, h + 10.0], 12.0, c.text, 0.75);
    ui.fill(screen, 8.0, rgb(0x55609f), 1.0);
    let card = Layout::new(m.settings.card_size, true, m.look.text_percent as f32 / 100.0).size;
    let scale = m.settings.card_scale as f32 / 100.0;
    // Worked out by the same code as the real card's place, in tenths of a logical pixel.
    let work = Rect { x: 0, y: 0, w: (m.work[0] * 10.0) as i32, h: (m.work[1] * 10.0) as i32 };
    let at = |p: Position, own: [u32; 2]| {
        let r = place::card(work, card, scale * 10.0, p, own);
        [screen[0] + r.x as f32 / 10.0 * k, screen[1] + r.y as f32 / 10.0 * k, r.w as f32 / 10.0 * k, r.h as f32 / 10.0 * k]
    };
    let spots = PLACES.map(|p| at(p, [0; 2]));
    let now = at(m.settings.position, m.settings.own_position);
    let (ix, iy): (Id, Id) = (id("pad x"), id("pad y"));
    let shown = [ui.anim(ix, now[0], 0.34), ui.anim(iy, now[1], 0.34)];
    let whole = id("pad");
    // The card lies on top: it is asked first.
    let t = ui.touch(whole, [shown[0], shown[1], now[2], now[3]], true);
    let mut here = [shown[0], shown[1], now[2], now[3]];
    let near = |x: f32, y: f32| spots.iter().position(|s| (s[0] - x).hypot(s[1] - y) < 16.0);
    if let (true, Some(mouse)) = (t.dragged, ui.mouse()) {
        let g = ui.grab();
        let (x, y) = ((mouse.0 - g.0).clamp(screen[0], screen[0] + w - now[2]), (mouse.1 - g.1).clamp(screen[1], screen[1] + h - now[3]));
        ui.hold(ix, x);
        ui.hold(iy, y);
        (here[0], here[1]) = (x, y);
        // One of the six pulls it in when it is let go near; anywhere else is the user's own place.
        let moved = (x - now[0]).hypot(y - now[1]) > 1.5;
        if !ui.held() && moved {
            if let Some(i) = near(x, y) {
                m.settings.position = PLACES[i];
            } else {
                let tenth = |v: f32| (v / k * 10.0).round() as i32;
                let put = Rect { x: tenth(x - screen[0]), y: tenth(y - screen[1]), w: tenth(now[2]), h: tenth(now[3]) };
                (m.settings.position, m.settings.own_position) = (Position::Custom, place::own(work, put));
            }
            (m.dirty, ui.again) = (true, true);
        }
    }
    for (i, s) in spots.iter().enumerate() {
        let s2 = ui.touch(id(("spot", i)), *s, false);
        let pulls = t.dragged && near(here[0], here[1]) == Some(i);
        ui.fill(*s, 5.0, rgb(0xffffff), if pulls { 0.4 } else if s2.over { 0.28 } else { 0.1 });
        ui.outline(*s, 5.0, 1.0, rgb(0xffffff), if pulls { 0.9 } else { 0.35 });
        if s2.clicked {
            (m.settings.position, m.dirty) = (PLACES[i], true);
        }
    }
    let grow = ui.anim(id("pad lift"), t.dragged as u8 as f32, 0.2);
    let lifted = [here[0] - grow * 1.5, here[1] - grow * 1.5, here[2] + grow * 3.0, here[3] + grow * 3.0];
    ui.fill([lifted[0], lifted[1] + 2.0 + 2.0 * grow, lifted[2], lifted[3]], 6.0, rgb(0), 0.28);
    ui.fill(lifted, 6.0, rgb(0x1c1c20), 1.0);
    let r = lifted[3].min(lifted[2]) * 0.26;
    ui.dot(lifted[0] + r + 6.0, lifted[1] + lifted[3] / 2.0, r, c.accent, 1.0);
    let x = lifted[0] + 2.0 * r + 12.0;
    let room = (lifted[0] + lifted[2] - x - 7.0).max(4.0);
    ui.fill([x, lifted[1] + lifted[3] / 2.0 - 4.5, room, 3.0], 1.5, rgb(0xffffff), 0.9);
    ui.fill([x, lifted[1] + lifted[3] / 2.0 + 2.0, room * 0.6, 2.5], 1.2, rgb(0xffffff), 0.5);
    ui.ring(t.focused, lifted, 6.0);
    if let Some((dx, dy)) = ui.arrows(t.focused) {
        let i = PLACES.iter().position(|p| *p == m.settings.position).unwrap_or(4) as i32;
        let (col, row) = ((i % 3 + dx).clamp(0, 2), (i / 3 + dy).clamp(0, 1));
        (m.settings.position, m.dirty) = (PLACES[(row * 3 + col) as usize], true);
    }
}

fn position(ui: &mut Ui, m: &mut Model) {
    ui.paragraph(m.t(
        "Drag the card on the small screen, or click one of the six places. Let go anywhere else and that is your own place.",
        "Arrastra la tarjeta en la pantalla pequeña o haz clic en uno de los seis lugares. Si la sueltas en otra parte, esa será tu propia posición.",
    ));
    ui.group("", |ui| {
        let place = m.t("Place it on the real screen", "Colocarla en la pantalla real");
        let size = ui.button_size(place);
        let a = ui.row(place_name(m), m.t("Where cards appear now.", "Donde aparecen ahora las tarjetas."), size);
        if ui.button("place", place, a, true) {
            m.ask = Some(Ask::Place);
        }
        ui.row(m.t("With more than one monitor", "Con más de un monitor"), m.t("Which one shows the card.", "Cuál muestra la tarjeta."), [0.0; 2]);
        let names = [m.t("The main one", "El principal"), m.t("The one with the mouse", "El que tiene el ratón")];
        if let Some(i) = ui.chips("monitor", &names, Some((m.settings.monitor == MonitorChoice::Cursor) as usize)) {
            (m.settings.monitor, m.dirty) = ([MonitorChoice::Primary, MonitorChoice::Cursor][i], true);
        }
    });
}

fn sounds(ui: &mut Ui, m: &mut Model) {
    ui.group("", |ui| {
        if ui.toggle("sound", m.t("Sound", "Sonido"), m.t("A short sound with each card.", "Un sonido corto con cada tarjeta."), m.settings.sound) {
            (m.settings.sound, m.dirty) = (!m.settings.sound, true);
        }
        let a = ui.row(m.t("Volume", "Volumen"), &format!("{} %", m.settings.volume), [260.0, 28.0]);
        let before = m.settings.volume;
        if let Some(v) = ui.slider("volume", a, before as f32 / 100.0, 0.05) {
            m.settings.volume = (v * 100.0).round() as u32;
            (m.dirty, m.replay) = (m.dirty || m.settings.volume != before, false);
        }
        let hear = m.t("Listen", "Escuchar");
        let size = ui.button_size(hear);
        let a = ui.row(m.t("Try it", "Pruébalo"), m.t("At this volume, with the device above.", "A este volumen, con el aparato de arriba."), size);
        if ui.button("listen", hear, a, false) {
            m.player.play(m.settings.sound_in, m.shown, false, m.settings.volume);
            m.replay = true;
        }
    });
    for leaving in [false, true] {
        let now = if leaving { m.settings.sound_out } else { m.settings.sound_in };
        if let Some(new) = gallery(ui, m, leaving, Some(now), None) {
            let to = if leaving { &mut m.settings.sound_out } else { &mut m.settings.sound_in };
            *to = new.unwrap_or_default();
            m.dirty = true;
        }
    }
    ui.paragraph(m.t(
        "To give a type of device or one of your devices its own sound, open it under Device types or My devices.",
        "Para dar un sonido propio a un tipo de aparato o a uno de tus aparatos, ábrelo en Tipos de aparato o en Mis dispositivos.",
    ));
}

fn sound_name(m: &Model, s: Sound) -> &'static str {
    match s {
        Sound::Auto => m.t("Automatic", "Automático"),
        Sound::Clay => m.t("Clay", "Arcilla"),
        Sound::Chime => m.t("Chime", "Campanitas"),
        Sound::Glass => m.t("Glass", "Cristal"),
        Sound::Marimba => "Marimba",
        Sound::Harp => m.t("Harp", "Arpa"),
        Sound::Drops => m.t("Drops", "Gotas"),
        Sound::Soft => m.t("Soft", "Suave"),
        Sound::Retro => "Retro",
        Sound::Hologram => m.t("Hologram", "Holograma"),
        Sound::None => m.t("No sound", "Sin sonido"),
    }
}

/// The gallery of sounds: a click chooses one and plays it. `like` is the choice "as for all", where there is one.
fn gallery(ui: &mut Ui, m: &mut Model, leaving: bool, now: Option<Sound>, like: Option<&'static str>) -> Option<Option<Sound>> {
    let title = if leaving { m.t("When it leaves", "Al desconectarse") } else { m.t("When it arrives", "Al conectarse") };
    let mut chosen = None;
    let kind = m.subject().0;
    ui.group(title, |ui| {
        let about = if leaving && !m.settings.card_on_disconnect {
            m.t("Only heard if you turn on the card for leaving devices, under General.", "Solo se oye si activas la tarjeta al desconectar, en General.")
        } else {
            m.t("Click one to hear it. Automatic plays chimes for earbuds and clay for the rest.", "Haz clic en uno para oírlo. Automático usa campanitas para los audífonos y arcilla para el resto.")
        };
        ui.row("", about, [0.0; 2]);
        let first = like.is_some() as usize;
        let at = now.and_then(|n| SOUNDS.iter().position(|s| *s == n)).map(|i| i + first).or(like.map(|_| 0));
        let names: Vec<&str> = like.into_iter().chain(SOUNDS.iter().map(|s| sound_name(m, *s))).collect();
        let new = ui.tiles(if leaving { "sound out" } else { "sound in" }, names.len(), 4, 46.0, at, |ui, i, a| {
            let c = ui.colors;
            let glyph = if like.is_some() && i == 0 { "\u{e8ab}" } else if i == names.len() - 1 { "\u{e74f}" } else { "\u{e768}" };
            ui.label(glyph, Type::sign(14), [a[0] + 10.0, a[1], 20.0, a[3]], if at == Some(i) { c.accent } else { c.soft });
            ui.label(names[i], BODY, [a[0] + 38.0, a[1], a[2] - 44.0, a[3]], c.text);
        });
        if let Some(i) = new {
            let sound = (i >= first).then(|| SOUNDS[i - first]);
            m.player.play(sound.unwrap_or(if leaving { m.settings.sound_out } else { m.settings.sound_in }), kind, leaving, m.settings.volume.max(10));
            m.replay = !leaving;
            chosen = Some(sound);
        }
    });
    chosen
}

fn style_names(m: &Model) -> [&'static str; 4] {
    ["Premium", "Retro", m.t("Clay", "Arcilla"), m.t("Hologram", "Holograma")]
}

fn kinds(ui: &mut Ui, m: &mut Model) {
    ui.paragraph(m.t(
        "Give each type its own style, color and sounds, or turn its cards off. Click one to open it.",
        "Dale a cada tipo su propio estilo, color y sonidos, o apaga sus tarjetas. Haz clic en uno para abrirlo.",
    ));
    let mut open = None;
    ui.group("", |ui| {
        ui.block(0.0);
        for (i, kind) in Kind::ALL.iter().enumerate() {
            let c = m.settings.kinds.get(kind.id());
            let about = match c {
                Some(c) if c.show == Some(false) => m.t("Without cards", "Sin tarjetas"),
                Some(_) => m.t("Customized", "Personalizado"),
                None => m.t("As for all", "Como todos"),
            };
            if list_row(ui, ("kind", i), sign(*kind), m.texts().name(*kind), about, c.is_some()) {
                open = Some(*kind);
            }
        }
        ui.y += 8.0;
    });
    if let Some(k) = open {
        m.open(Detail::Kind(k));
        ui.rewind();
    }
}

fn list_row(ui: &mut Ui, key: (&str, usize), glyph: &str, name: &str, about: &str, lit: bool) -> bool {
    let h = 50.0 * ui.text_scale.max(1.0);
    let a = [ui.x + 8.0, ui.y, ui.w - 16.0, h];
    let c = ui.colors;
    let one = id(("row", key));
    let t = ui.touch(one, a, true);
    let over = ui.anim(id((one, 0)), if t.held { 1.0 } else if t.over { 0.6 } else { 0.0 }, 0.15);
    ui.fill(a, 10.0, c.control, over);
    ui.label(glyph, Type::sign(20), [a[0] + 10.0, a[1], 28.0, h], if lit { c.accent } else { c.text });
    let right = ui.measure(about, SMALL, 300.0)[0].ceil() + 4.0;
    ui.label(name, STRONG, [a[0] + 52.0, a[1], a[2] - 52.0 - right - 44.0, h], c.text);
    ui.label(about, SMALL, [a[0] + a[2] - right - 34.0, a[1], right, h], if lit { c.text } else { c.soft });
    ui.label("\u{e76c}", Type::sign(11), [a[0] + a[2] - 28.0, a[1], 18.0, h], c.soft);
    ui.ring(t.focused, a, 10.0);
    ui.y += h;
    t.clicked
}

fn devices(ui: &mut Ui, m: &mut Model) {
    ui.paragraph(m.t(
        "Your paired Bluetooth devices and what is plugged in now. Open one to rename it or to give it its own style and sounds.",
        "Tus aparatos Bluetooth emparejados y lo que está conectado ahora. Abre uno para cambiarle el nombre o darle su propio estilo y sonidos.",
    ));
    let all = m.devices();
    let mut open = None;
    if all.is_empty() {
        ui.group("", |ui| _ = ui.row(m.t("Nothing yet", "Nada todavía"), m.t("Pair a device in Windows or plug one in, and it will show up here.", "Empareja un aparato en Windows o conecta uno, y aparecerá aquí."), [0.0; 2]));
    }
    let parts = [(true, m.t("Connected", "Conectados")), (false, m.t("Not connected", "Sin conexión"))];
    for (connected, title) in parts {
        let some: Vec<&Seen> = all.iter().filter(|s| s.connected == connected).collect();
        if some.is_empty() {
            continue;
        }
        ui.group(title, |ui| {
            ui.block(0.0);
            for (i, s) in some.iter().enumerate() {
                let (d, own) = (&s.device, m.settings.devices.get(&s.device.key));
                let about = match (d.battery, &d.volume) {
                    _ if own.is_some_and(|c| c.show == Some(false)) => m.t("Without cards", "Sin tarjetas").to_string(),
                    (Some(b), _) => format!("{} {b} %", m.t("Battery", "Batería")),
                    (_, Some(v)) => v.root.trim_end_matches('\\').into(),
                    _ if own.is_some() => m.t("Customized", "Personalizado").into(),
                    _ => m.texts().name(m.kind(d)).into(),
                };
                if list_row(ui, (if connected { "here" } else { "away" }, i), sign(m.kind(d)), &m.name(d), &about, own.is_some()) {
                    open = Some(d.key.clone());
                }
            }
            ui.y += 8.0;
        });
    }
    if let Some(key) = open {
        m.open(Detail::Device(key));
        ui.rewind();
    }
}

fn detail(ui: &mut Ui, m: &mut Model, d: &Detail) {
    let (kind, _) = m.subject();
    let choice = match d {
        Detail::Kind(k) => m.settings.kinds.get(k.id()),
        Detail::Device(key) => m.settings.devices.get(key),
    }
    .cloned()
    .unwrap_or_default();
    let like = if matches!(d, Detail::Kind(_)) { m.t("As for all", "Como todos") } else { m.t("As its type", "Como su tipo") };
    let mut new = choice.clone();
    ui.group("", |ui| {
        if let Detail::Device(key) = d {
            let a = ui.row(m.t("Name", "Nombre"), m.t("Only inside RustyPop. Leave it empty to get the original back.", "Solo dentro de RustyPop. Déjalo vacío para recuperar el original."), [270.0, 36.0 * ui.text_scale.max(1.0)]);
            let c = ui.colors;
            let focused = ui.touch(id(FIELD), a, true).focused;
            ui.fill(a, 9.0, c.control, 1.0);
            ui.outline([a[0] + 0.5, a[1] + 0.5, a[2] - 1.0, a[3] - 1.0], 9.0, if focused { 2.0 } else { 1.0 }, if focused { c.accent } else { c.line }, 1.0);
            m.field = Some(a);
            let own = m.device(key).kind;
            let auto = format!("{} ({})", m.t("Automatic", "Automático"), m.texts().name(own).to_lowercase());
            ui.row(m.t("What it is", "Qué es"), m.t("Pick the right one if RustyPop took it for something else.", "Elige el correcto si RustyPop lo tomó por otra cosa."), [0.0; 2]);
            let names: Vec<&str> = [auto.as_str()].into_iter().chain(Kind::ALL.iter().map(|k| m.texts().name(*k))).collect();
            let at = choice.kind.as_deref().and_then(Kind::named).and_then(|k| Kind::ALL.iter().position(|x| *x == k)).map_or(0, |i| i + 1);
            if let Some(i) = ui.chips("kind", &names, Some(at)) {
                new.kind = i.checked_sub(1).map(|i| Kind::ALL[i].id().into());
            }
        }
        let shown = m.settings.chosen(kind.id(), if let Detail::Device(key) = d { Some(key) } else { None }).show;
        if ui.toggle("show", m.t("Show its cards", "Mostrar sus tarjetas"), m.t("When it is off, it connects without a card and without a sound.", "Si está apagado, se conecta sin tarjeta y sin sonido."), shown) {
            new.show = Some(!shown);
        }
    });
    ui.group(m.t("Look", "Aspecto"), |ui| {
        ui.row(m.t("Style", "Estilo"), "", [0.0; 2]);
        let names: Vec<&str> = [like].into_iter().chain(style_names(m)).collect();
        let at = choice.model_style.and_then(|s| STYLES.iter().position(|x| *x == s)).map_or(0, |i| i + 1);
        if let Some(i) = ui.chips("style", &names, Some(at)) {
            new.model_style = i.checked_sub(1).map(|i| STYLES[i]);
        }
        let names = [m.t("Its own", "El suyo"), m.t("Graphite", "Grafito"), m.t("Silver", "Plata"), m.t("Blue", "Azul"), "Coral", m.t("Green", "Verde"), m.t("Lilac", "Lila"), m.t("Sand", "Arena")];
        ui.row("Color", "", [0.0; 2]);
        let at = choice.tone.and_then(|t| Tone::ALL.iter().position(|x| *x == t)).map_or(0, |i| i + 1);
        let i = ui.tiles("tone", 8, 8, 66.0, Some(at), |ui, i, a| {
            let f = i.checked_sub(1).map_or_else(|| kind.finish(), |i| Finish::of(Tone::ALL[i]));
            let (x, y) = (a[0] + a[2] / 2.0, a[1] + 25.0);
            ui.dot(x, y, 13.0, rgb(f.body), 1.0);
            ui.dot(x + 5.0, y + 5.0, 3.5, rgb(f.light), 1.0);
            ui.outline([x - 13.0, y - 13.0, 26.0, 26.0], 13.0, 1.0, ui.colors.text, 0.2);
            ui.label(names[i], SMALL.centered(), [a[0], a[1] + 41.0, a[2], 20.0], ui.colors.text);
        });
        if let Some(i) = i {
            new.tone = i.checked_sub(1).map(|i| Tone::ALL[i]);
        }
    });
    for leaving in [false, true] {
        if let Some(s) = gallery(ui, m, leaving, if leaving { choice.sound_out } else { choice.sound_in }, Some(like)) {
            *(if leaving { &mut new.sound_out } else { &mut new.sound_in }) = s;
        }
    }
    let reset = m.t("Undo all of this", "Deshacer todo esto");
    if choice != Choice::default() {
        let size = ui.button_size(reset);
        if ui.button("reset", reset, [ui.x + 4.0, ui.y, size[0], size[1]], false) {
            new = Choice::default();
            ui.focus = None;
        }
        ui.y += size[1] + 20.0;
    }
    if new != choice {
        if let Some(c) = m.choice() {
            *c = new;
        }
        m.changed();
        ui.again = true;
    }
}

fn general(ui: &mut Ui, m: &mut Model) {
    ui.group("", |ui| {
        if ui.toggle("startup", m.t("Start with Windows", "Iniciar con Windows"), m.t("RustyPop waits beside the clock from the moment you sign in.", "RustyPop espera junto al reloj desde que inicias sesión."), m.autostart) {
            let done = if m.autostart { autostart::remove(autostart::name()) } else { autostart::add(autostart::name()).inspect_err(|e| log::error!("the startup entry cannot be written: {e}")).is_ok() };
            if done {
                m.autostart = !m.autostart;
            }
        }
    });
    ui.group(m.t("Also tell me", "Avísame también"), |ui| {
        if ui.toggle("low", m.t("When a battery runs low", "Cuando se agote una batería"), m.t("Once, at 20 %. Only for devices that tell Windows how full they are.", "Una vez, al llegar al 20 %. Solo en aparatos que le dicen a Windows cuánta les queda."), m.settings.low_battery_alert) {
            (m.settings.low_battery_alert, m.dirty) = (!m.settings.low_battery_alert, true);
        }
        if ui.toggle("leaves", m.t("When a device disconnects", "Cuando se desconecte un aparato"), m.t("Mice, keyboards and pens that go to sleep are never told.", "Los ratones, teclados y lápices que se duermen no se avisan nunca."), m.settings.card_on_disconnect) {
            (m.settings.card_on_disconnect, m.dirty) = (!m.settings.card_on_disconnect, true);
        }
    });
    ui.group(m.t("Animation", "Animación"), |ui| {
        ui.row(m.t("Frames per second", "Cuadros por segundo"), m.t("30 spares the battery and the graphics card. Automatic uses 30 on battery and 60 when plugged in.", "30 cuida la batería y la gráfica. Automático usa 30 con batería y 60 enchufado."), [0.0; 2]);
        const RATES: [FrameRate; 3] = [FrameRate::Sixty, FrameRate::Thirty, FrameRate::Auto];
        if let Some(i) = ui.chips("frames", &["60", "30", m.t("Automatic", "Automático")], RATES.iter().position(|r| *r == m.settings.frame_rate)) {
            (m.settings.frame_rate, m.dirty) = (RATES[i], true);
        }
    });
    ui.group(m.t("About", "Acerca de"), |ui| {
        ui.row(
            concat!("RustyPop ", env!("CARGO_PKG_VERSION")),
            m.t(
                "It never uses the internet. The names of your devices stay on this PC. The glass background looks at the screen behind the card only to draw it: nothing is kept.",
                "Nunca usa internet. Los nombres de tus aparatos no salen de este PC. El fondo de cristal mira la pantalla detrás de la tarjeta solo para dibujarlo: no guarda nada.",
            ),
            [0.0; 2],
        );
    });
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn model() -> Model {
        Model {
            settings: Settings::default(),
            file: None,
            look: Look::of_windows(Some("dark")),
            lang: Lang::Es,
            page: Page::Card,
            detail: None,
            shown: Kind::Buds,
            seen: vec![],
            autostart: false,
            welcome: false,
            player: Player::default(),
            dirty: false,
            failed: false,
            replay: false,
            field: None,
            ask: None,
            work: [1536.0, 824.0],
        }
    }

    #[test]
    fn a_name_is_kept_only_when_it_is_another_one() {
        let mut m = model();
        m.seen = vec![Seen { connected: true, device: Device { key: "k".into(), name: Some("BT5.4 Mouse".into()), kind: Kind::Mouse, ..Device::default() } }];
        m.detail = Some(Detail::Device("k".into()));
        assert_eq!(m.field_text(), "BT5.4 Mouse");
        m.rename("  Mi ratón ");
        assert_eq!(m.field_text(), "Mi ratón");
        m.rename("");
        assert_eq!(m.field_text(), "BT5.4 Mouse");
        m.rename("BT5.4 Mouse");
        m.save();
        assert!(m.settings.devices.is_empty(), "nothing is left behind");
    }

    #[test]
    fn a_device_that_is_away_is_still_listed_when_it_has_choices() {
        let mut m = model();
        m.settings.devices.insert("x".into(), Choice { name: Some("Disco".into()), kind: Some("ssd".into()), ..Choice::default() });
        let all = m.devices();
        assert_eq!((all.len(), all[0].connected, m.name(&all[0].device).as_str(), m.kind(&all[0].device)), (1, false, "Disco", Kind::Ssd));
    }
}
