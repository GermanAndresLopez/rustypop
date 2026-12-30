//! What the settings say and change, page by page.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use super::drawings::{Screen, model_of, rgb};
use super::preview::{Spec, buttons};
use super::ui::{between, BODY, HEAD, Id, SMALL, STRONG, TITLE, Type, Ui, id};
use crate::autostart;
use crate::card::models::{Finish, Kind};
use crate::card::place::{self, Rect};
use crate::card::{Area, Layout};
use crate::cards;
use crate::config::{NEWS, CardSize, CardStyle, Choice, FrameRate, ModelStyle, MonitorChoice, Notify, Position, Settings, Sound, Tone};
use crate::devices::{Device, Seen};
use crate::lang::Lang;
use crate::look::{Color, Look};
use crate::sound::{self, Player};
use crate::{child, logging, paths};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Card,
    Place,
    Sounds,
    Kinds,
    Devices,
    Notices,
    General,
    Help,
}

/// Where the page begins and how wide it is: in the middle of the room beside the list of pages.
pub fn column(size: [f32; 2]) -> [f32; 2] {
    let room = size[0] - SIDE - 48.0;
    let w = room.min(WIDEST);
    [(SIDE + 24.0 + (room - w) / 2.0).round(), w]
}

impl Page {
    /// In the order of the list: the notification itself, the devices, and the program.
    pub const ALL: [Page; 8] = [Page::Card, Page::Place, Page::Sounds, Page::Notices, Page::Devices, Page::Kinds, Page::General, Page::Help];

    /// For `--page`.
    pub fn named(name: &str) -> Option<Page> {
        let names = ["card", "place", "sounds", "notices", "devices", "kinds", "general", "help"];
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
    /// Another language was chosen; the settings are saved.
    Language,
    /// The icon beside the clock was switched on or off; the settings are saved.
    Tray,
    /// Another choice of what is told; the settings are saved.
    Nap,
    Quit,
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
    /// The introduction has just been seen.
    pub welcome: bool,
    /// What is new in this version is shown, in place of the pages.
    pub news: bool,
    /// The introduction or the news begin: what moves in them is still to come.
    pub begins: bool,
    pub player: Player,
    /// Something is not saved yet.
    pub dirty: bool,
    /// The last saving did not work.
    pub failed: bool,
    /// The last lines of the log, the newest first, read when its page is opened.
    pub log: Vec<String>,
    /// Of those only warnings and errors.
    pub problems: bool,
    /// The list of devices has the hidden ones too.
    pub all_devices: bool,
    /// The name of the copy that was saved, or that it could not be.
    pub copied: Option<Result<String, ()>>,
    /// The preview shall play.
    pub replay: bool,
    /// Where the field for a device's name is, while there is one.
    pub field: Option<Area>,
    pub ask: Option<Ask>,
    /// The main monitor's work area in logical pixels.
    pub work: [f32; 2],
}

pub const SIDE: f32 = 214.0;
/// The page is not wider than this, however wide the window is.
const WIDEST: f32 = 740.0;
const TOP: f32 = 78.0;
const STAGE: f32 = 264.0;
pub const FIELD: &str = "name field";

const SOUNDS: [Sound; 11] =
    [Sound::Auto, Sound::Clay, Sound::Chime, Sound::Glass, Sound::Marimba, Sound::Harp, Sound::Drops, Sound::Soft, Sound::Retro, Sound::Hologram, Sound::None];
const STYLES: [ModelStyle; 4] = [ModelStyle::Premium, ModelStyle::Retro, ModelStyle::Clay, ModelStyle::Hologram];
const DURATIONS: [u32; 8] = [3, 5, 8, 10, 15, 30, 60, 0];

impl Model {
    pub fn t(&self, english: &'static str) -> &'static str {
        self.lang.t(english)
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
        self.settings.devices.retain(|_, c| !c.is_empty());
        for s in &self.seen {
            if let Some(c) = self.settings.devices.get_mut(&s.device.key) {
                let label = s.device.volume.as_ref().map(|v| v.label.clone()).filter(|l| !l.is_empty());
                (c.seen_name, c.seen_kind) = (label.or(s.device.name.clone()), Some(s.device.kind.id().into()));
            }
        }
        if let Some(file) = &self.file {
            let saved = self.settings.save(file);
            self.failed = saved.is_err();
            if let Err(e) = saved {
                log::error!("the settings cannot be saved: {e}");
            }
        }
    }

    pub fn go(&mut self, page: Page) {
        (self.page, self.detail, self.copied) = (page, None, None);
        self.read_log();
    }

    /// What was written since then belongs to the page too.
    pub fn read_log(&mut self) {
        if let (Page::Help, Some(dir)) = (self.page, self.folder()) {
            self.log = logging::latest(&dir, ENTRIES);
        }
    }

    fn folder(&self) -> Option<PathBuf> {
        Some(self.file.as_ref()?.parent()?.into())
    }

    fn open(&mut self, detail: Detail) {
        (self.detail, self.replay) = (Some(detail), true);
    }

    /// Everything seen now, and the devices with choices of their own that are not here.
    fn devices(&self) -> Vec<Seen> {
        let mut all = self.seen.clone();
        for (key, c) in &self.settings.devices {
            if !all.iter().any(|s| s.device.key == *key) {
                let kind = c.seen_kind.as_deref().or(c.kind.as_deref()).and_then(Kind::named).unwrap_or(Kind::Generic);
                all.push(Seen { connected: false, device: Device { key: key.clone(), kind, name: c.seen_name.clone(), ..Device::default() } });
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
        own.or_else(|| d.volume.as_ref().map(|v| v.label.clone()).filter(|l| !l.is_empty())).or_else(|| d.name.clone()).unwrap_or_else(|| self.lang.kind(self.kind(d)).into())
    }

    /// The numbers of devices that have the same name, by their keys.
    fn twins(&self, all: &[Seen]) -> HashMap<String, usize> {
        let mut names: BTreeMap<String, Vec<&str>> = BTreeMap::new();
        for s in all {
            names.entry(self.name(&s.device).to_lowercase()).or_default().push(&s.device.key);
        }
        names.retain(|_, keys| keys.len() > 1);
        // By the key, so that the number stays when one of them connects.
        names.values_mut().for_each(|keys| keys.sort_unstable());
        names.values().flat_map(|keys| keys.iter().enumerate().map(|(i, k)| (k.to_string(), i + 1))).collect()
    }

    /// Switches the notifications of one device on or off.
    fn mute(&mut self, key: &str, kind: Kind) {
        let of_kind = self.settings.chosen(kind.id(), None).show;
        let on = !self.settings.chosen(kind.id(), Some(key)).show;
        // What holds for its kind need not be said again.
        self.settings.devices.entry(key.into()).or_default().show = (on != of_kind).then_some(on);
        self.dirty = true;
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
        if !self.settings.welcomed || self.news || self.stage().is_none() || self.page == Page::Place {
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
                cards::arrival(&d, Some(&self.name(&d)), self.lang)
            }
            None => cards::example(kind, self.lang, false),
        };
        Some(Spec { kind, model_style, tone, card_style: self.settings.card_style, size: self.settings.card_size, content })
    }

    /// Another language, at once; `None` is the one of rustyfiles or Windows, which the program knows.
    fn speak(&mut self, lang: Option<Lang>) {
        self.settings.language = lang.map(|l| l.code().into());
        self.lang = lang.unwrap_or(self.lang);
        (self.dirty, self.ask) = (true, Some(Ask::Language));
    }

    /// The height of the stage above the page.
    fn stage(&self) -> Option<f32> {
        (self.detail.is_some() || matches!(self.page, Page::Card | Page::Place | Page::Sounds)).then_some(STAGE)
    }

    pub fn stage_area(&self, size: [f32; 2]) -> Option<Area> {
        // In a low window the page needs its room too.
        let [x, w] = column(size);
        self.stage().map(|h| [x, TOP, w, h.min((size[1] - TOP) * 0.5)])
    }

    /// Where the buttons for the preview are.
    pub fn stage_buttons(&self, stage: Area) -> Area {
        buttons(stage, (self.settings.position, self.settings.own_position), if self.detail.is_some() { 44.0 } else { 268.0 })
    }

    /// Its sign, the colour of the sign's ground, and its name.
    fn page_name(&self, page: Page) -> (&'static str, u32, &'static str) {
        match page {
            Page::Card => ("\u{e790}", 0x8a63e8, self.t("Appearance")),
            Page::Place => ("\u{e7f4}", 0x2f7fe6, self.t("Position")),
            Page::Sounds => ("\u{e767}", 0xe0527a, self.t("Sounds")),
            Page::Kinds => ("\u{e772}", 0xe07a2c, self.t("Device types")),
            Page::Devices => ("\u{e702}", 0x1f9fb8, self.t("My devices")),
            Page::Notices => ("\u{ea8f}", 0xc9922a, self.t("When to tell me")),
            Page::General => ("\u{e713}", 0x74777f, self.t("General")),
            Page::Help => ("\u{e897}", 0x3a9a5c, self.t("Help")),
        }
    }
}

/// The whole window. The stage of a preview is left to `stage`, which draws it.
pub fn window(ui: &mut Ui, m: &mut Model, size: [f32; 2], stage: impl FnOnce(&mut Ui, Area)) {
    m.field = None;
    if !m.settings.welcomed {
        return introduction(ui, m, size);
    }
    if m.news {
        return news(ui, m, size);
    }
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
        [ui.x, ui.w] = column(size);
        if m.failed {
            let text = m.t("Your changes could not be saved. Is the disk full or the file open somewhere else?");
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
                Page::Notices => notices(ui, m),
                Page::General => general(ui, m),
                Page::Help => help(ui, m),
            },
        }
    });
}

/// The desktop in the introduction.
const SCENE: [f32; 2] = [430.0, 196.0];

/// The first thing anybody sees: who we are, and in which language.
fn introduction(ui: &mut Ui, m: &mut Model, size: [f32; 2]) {
    let c = ui.colors;
    let (logo, words, guest) = (id("logo"), id("words"), id("guest"));
    if std::mem::take(&mut m.begins) {
        // Both begin at nothing.
        for (i, response) in [(logo, 0.5), (words, 0.9), (guest, 1.5)] {
            ui.anim(i, 0.0, response);
        }
        ui.again = true;
        ui.focus = Some(ui.button_id("begin"));
    }
    let here = [ui.anim(logo, 1.0, 0.5), ui.anim(words, 1.0, 0.9)].map(|v| v.clamp(0.0, 1.0));
    let langs: Vec<Lang> = Lang::all().collect();
    let columns = langs.len().clamp(2, 4);
    let wide = (190.0 * columns as f32).min(size[0] - 96.0);
    let tile = 50.0 * ui.text_scale.max(1.0);
    let rows = langs.len().div_ceil(columns) as f32;
    let whole = 198.0 + SCENE[1] + 18.0 + rows * (tile + 10.0);
    ui.scrolling([0.0, 0.0, size[0], size[1]], |ui| {
        let middle = ui.x + ui.w / 2.0;
        ui.y += ((size[1] - whole) / 2.0 - 8.0).max(12.0);
        // What it does, in one picture: the logo on a desktop, and then a notification comes in.
        let scene = Screen::new([middle - SCENE[0] / 2.0, ui.y, SCENE[0], SCENE[1]], 16.0);
        ui.desktop(&scene, 24.0, here[0]);
        let big = 92.0 * (0.7 + 0.3 * here[0]);
        ui.logo([middle - big / 2.0, ui.y + 76.0 - big / 2.0, big, big], here[0]);
        let late = ((ui.anim(guest, 1.0, 1.5) - 0.45) / 0.55).clamp(0.0, 1.0);
        if late > 0.0 {
            let light = m.look.theme == crate::look::Theme::Light;
            let card = [scene.a[0] + SCENE[0] - 136.0, ui.y + SCENE[1] - 24.0 - 50.0 + (1.0 - late) * 80.0, 124.0, 42.0];
            ui.clipped([scene.a[0], scene.a[1], SCENE[0], SCENE[1] - 24.0], |ui| ui.small_card(&scene, card, CardStyle::Glass, light, model_of(Kind::Buds, ModelStyle::Premium)));
        }
        ui.y += SCENE[1] + 18.0;
        let rise = 10.0 * (1.0 - here[1]);
        let (strong, soft) = (between(c.ground, c.text, here[1]), between(c.ground, c.soft, here[1]));
        let (x, w) = (ui.x, ui.w);
        let line = |ui: &mut Ui, text: &str, t: Type, color, after: f32| {
            let h = ui.text(text, t.wrapped().centered(), x, ui.y + rise, w, color);
            ui.y += h + after;
        };
        line(ui, "RustyPop", TITLE, strong, 6.0);
        line(ui, m.t("A notification for every device you connect."), BODY, soft, 34.0);
        line(ui, m.t("Choose your language"), STRONG, strong, 12.0);
        (ui.x, ui.w) = (middle - wide / 2.0, wide);
        let at = langs.iter().position(|l| *l == m.lang);
        let new = ui.tiles("languages", langs.len(), columns, tile, at, |ui, i, a| ui.label(langs[i].name(), STRONG.centered(), a, c.text));
        if let Some(i) = new {
            m.speak(Some(langs[i]));
            ui.again = true;
            if !ui.keyboard {
                // After a click Enter goes on; who goes through the languages with the arrows stays there.
                ui.focus = Some(ui.button_id("begin"));
            }
        }
        ui.y += 26.0;
        let go = m.t("Continue");
        let b = ui.button_size(go);
        let b = [b[0].max(170.0), b[1]];
        if ui.button("begin", go, [middle - b[0] / 2.0, ui.y, b[0], b[1]], true) {
            // Who has not chosen a language goes on with the one of rustyfiles or Windows, also when that changes.
            (m.settings.welcomed, m.welcome, m.replay, m.dirty) = (true, true, true, true);
            ui.focus = None;
            ui.rewind();
            ui.again = true;
        }
        ui.y += b[1] + 12.0;
    });
}

/// The devices that came with this version, above its news.
const NEW: [Kind; 7] = [Kind::Monitor, Kind::Printer, Kind::Scanner, Kind::Drawing, Kind::Wheel, Kind::Wired, Kind::Sd];

/// Once after an update, and from the page Help: what is new, in a few lines.
fn news(ui: &mut Ui, m: &mut Model, size: [f32; 2]) {
    let c = ui.colors;
    let come = id("news come");
    if std::mem::take(&mut m.begins) {
        ui.anim(come, 0.0, 0.9);
        ui.again = true;
        ui.focus = Some(ui.button_id("news end"));
        ui.rewind();
    }
    if m.settings.news != NEWS {
        // Seen is seen, also when the window is closed right away.
        (m.settings.news, m.dirty) = (NEWS.into(), true);
    }
    let here = ui.anim(come, 1.0, 0.9);
    let go = m.t("Continue");
    let b = ui.button_size(go);
    let b = [b[0].max(170.0), b[1]];
    let foot = b[1] + 32.0;
    let wide = (size[0] - 96.0).min(660.0);
    ui.scrolling([0.0, 0.0, size[0], size[1] - foot], |ui| {
        (ui.x, ui.w) = ((size[0] - wide) / 2.0, wide);
        ui.y += 22.0;
        let title = format!("{} {NEWS}", m.t("New in RustyPop"));
        ui.y += ui.text(&title, TITLE.wrapped().centered(), ui.x, ui.y, wide, c.text) + 12.0;
        // One after the other they rise into their places.
        let each = wide / NEW.len() as f32;
        for (i, kind) in NEW.into_iter().enumerate() {
            let t = ((here - i as f32 * 0.07) / 0.55).clamp(0.0, 1.0);
            ui.device(model_of(kind, ModelStyle::Premium), [ui.x + i as f32 * each, ui.y + (1.0 - t) * 14.0, each, 84.0], t);
        }
        ui.y += 98.0;
        ui.group("", |ui| {
            let all = [
                ("\u{e772}", 0xe07a2c, m.t("Seven more types of device"), m.t("Monitors, printers, scanners, drawing tablets, steering wheels, wired headphones and SD cards.")),
                ("\u{ea8f}", 0xc9922a, m.t("You decide when it tells you"), m.t("Smart, Always or Like Windows. You also choose how long mice and keyboards may sleep before they are told again.")),
                ("\u{e702}", 0x1f9fb8, m.t("A switch for each device"), m.t("Under My devices you turn off the notifications of just one device.")),
                ("\u{e790}", 0x8a63e8, m.t("Clearer settings"), m.t("In three groups, with the real notification on your own wallpaper as the preview.")),
                ("\u{e774}", 0x2f7fe6, m.t("Now in Korean too"), m.t("Contributed by scarlel96-design. Thank you!")),
                ("\u{e90f}", 0x3a9a5c, m.t("Faults corrected"), m.t("The settings no longer stay white, and a device that comes back is always told.")),
            ];
            for (glyph, color, title, about) in all {
                ui.mark(glyph, color);
                ui.row(title, about, [0.0; 2]);
            }
        });
    });
    if ui.button("news end", go, [(size[0] - b[0]) / 2.0, size[1] - foot + 12.0, b[0], b[1]], true) {
        (m.news, m.replay) = (false, true);
        ui.focus = None;
        ui.rewind();
        ui.again = true;
    }
}

fn side(ui: &mut Ui, m: &mut Model, size: [f32; 2]) {
    let c = ui.colors;
    ui.fill([0.0, 0.0, SIDE, size[1]], 0.0, c.side, 1.0);
    ui.logo([22.0, 24.0, 26.0, 26.0], 1.0);
    ui.label("RustyPop", HEAD, [58.0, 24.0, SIDE - 70.0, 26.0], c.text);
    // What the pages are about, and which one is the first of each part.
    let parts = [(0, m.t("Notification")), (4, m.t("Devices")), (6, m.t("Program"))];
    const HEADING: f32 = 30.0;
    let (top, count) = (60.0, Page::ALL.len() as f32);
    let h = (38.0 * ui.text_scale.max(1.0)).min((size[1] - top - 12.0 - HEADING * parts.len() as f32) / count - 4.0);
    let y = |i: usize| top + i as f32 * (h + 4.0) + parts.iter().filter(|p| p.0 <= i).count() as f32 * HEADING;
    let mut new = None;
    // One stop for the Tab key: the arrows go through the pages.
    let whole = id("pages");
    let (left, wide) = (12.0, SIDE - 24.0);
    for (i, name) in parts {
        ui.label(name, SMALL, [left + 12.0, y(i) - HEADING + 4.0, wide - 20.0, HEADING - 6.0], c.soft);
    }
    let at = Page::ALL.iter().position(|p| *p == m.page).unwrap_or(0);
    let slide = ui.anim(id("page mark"), y(at), 0.28);
    ui.fill([left, slide, wide, h], 9.0, c.control, 1.0);
    ui.fill([left, slide + h / 2.0 - 8.0, 3.0, 16.0], 1.5, c.accent, 1.0);
    for (i, page) in Page::ALL.iter().enumerate() {
        let a = [left, y(i), wide, h];
        let t = ui.touch(id((whole, i)), a, false);
        if t.over && i != at {
            ui.fill(a, 9.0, c.control, if t.held { 0.9 } else { 0.5 });
        }
        let (glyph, color, name) = m.page_name(*page);
        ui.badge(glyph, color, [a[0] + 10.0, a[1] + h / 2.0 - 12.5, 25.0, 25.0]);
        ui.label(name, if i == at { STRONG } else { BODY }, [a[0] + 46.0, a[1], a[2] - 50.0, h], c.text);
        // Choosing a page answers to the press itself.
        if t.held && ui.pressed() {
            new = Some(*page);
            ui.focus = Some(whole);
        }
    }
    let t = ui.touch(whole, [left, y(at), wide, h], true);
    ui.ring(t.focused, [left, y(at), wide, h], 9.0);
    if let Some(way) = ui.arrow(t.focused) {
        new = Some(Page::ALL[(at as i32 + way).rem_euclid(Page::ALL.len() as i32) as usize]);
    }
    if let Some(page) = new {
        m.go(page);
        ui.rewind();
        ui.again = true;
    }
}

fn header(ui: &mut Ui, m: &mut Model, size: [f32; 2]) {
    let [left, wide] = column(size);
    let mut x = left + 4.0;
    let c = ui.colors;
    if m.detail.is_some() {
        let a = [left - 4.0, 26.0, 36.0, 36.0];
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
        Some(Detail::Kind(k)) => m.lang.kind(*k).to_string(),
        Some(Detail::Device(key)) => m.name(&m.device(key)),
        None => m.page_name(m.page).2.into(),
    };
    let show = m.t("Show it on the screen");
    let button = m.stage().map(|_| ui.button_size(show));
    let room = left + wide - x - button.map_or(0.0, |b| b[0] + 16.0);
    ui.label(&name, TITLE, [x, 22.0, room, 44.0], c.text);
    if let Some(b) = button
        && ui.button("show", show, [left + wide - b[0], 44.0 - b[1] / 2.0, b[0], b[1]], true)
    {
        let (kind, key) = m.subject();
        m.ask = Some(Ask::Demo(kind, key));
    }
}

/// The buttons on the desktop of the preview: which device is shown, and once more. A click on the desktop plays it again too.
fn around_stage(ui: &mut Ui, m: &mut Model, a: Area) {
    let white = rgb(0xffffff);
    let b = m.stage_buttons(a);
    ui.fill(b, 18.0, rgb(0x14161f), 0.72);
    ui.outline([b[0] + 0.5, b[1] + 0.5, b[2] - 1.0, b[3] - 1.0], 17.5, 1.0, white, 0.18);
    let press = |ui: &mut Ui, key: &str, glyph: &str, x: f32| {
        let r = [x, b[1] + 3.0, 30.0, 30.0];
        let t = ui.touch(id(("stage", key)), r, true);
        ui.fill(r, 15.0, white, if t.held { 0.38 } else if t.over { 0.24 } else { 0.0 });
        ui.label(glyph, Type::sign(13), r, white);
        ui.ring(t.focused, r, 15.0);
        t.clicked
    };
    if m.detail.is_none() {
        let mut way = 0;
        if press(ui, "before", "\u{e76b}", b[0] + 3.0) {
            way = -1;
        }
        let name = m.lang.kind(m.shown);
        ui.label(name, STRONG.centered(), [b[0] + 36.0, b[1], b[2] - 106.0, b[3]], white);
        if press(ui, "after", "\u{e76c}", b[0] + b[2] - 67.0) {
            way = 1;
        }
        if way != 0 {
            let at = Kind::ALL.iter().position(|k| *k == m.shown).unwrap_or(0) as i32;
            (m.shown, m.replay) = (Kind::ALL[(at + way).rem_euclid(Kind::ALL.len() as i32) as usize], true);
        }
    }
    if press(ui, "again", "\u{e72c}", if m.detail.is_some() { b[0] + 7.0 } else { b[0] + b[2] - 34.0 }) | ui.touch(id("replay"), a, false).clicked {
        m.replay = true;
    }
}

fn card(ui: &mut Ui, m: &mut Model) {
    if m.welcome {
        let (title, about) = (
            m.t("Welcome! Connect something, or see it now"),
            m.t("RustyPop works in the background. When a device connects, its notification appears for a few seconds."),
        );
        ui.group("", |ui| {
            let see = m.t("See a demo");
            let size = ui.button_size(see);
            let a = ui.row(title, about, size);
            if ui.button("welcome", see, a, true) {
                m.ask = Some(Ask::Demo(Kind::Buds, None));
            }
        });
    }
    let light = m.look.theme == crate::look::Theme::Light;
    ui.group(m.t("Background"), |ui| {
        const ALL: [CardStyle; 6] = [CardStyle::Auto, CardStyle::Glass, CardStyle::Light, CardStyle::Dark, CardStyle::Black, CardStyle::None];
        let names = [m.t("Automatic"), m.t("Glass"), m.t("Light"), m.t("Dark"), m.t("Black"), m.t("None")];
        ui.row(m.t("The notification's background"), m.t("Automatic follows the theme of rustyfiles or Windows."), [0.0; 2]);
        let at = ALL.iter().position(|s| *s == m.settings.card_style);
        let model = model_of(m.shown, m.settings.model_style);
        let new = ui.tiles("card style", 6, 3, 112.0, at, |ui, i, a| {
            let s = Screen::new([a[0] + 7.0, a[1] + 7.0, a[2] - 14.0, a[3] - 38.0], 8.0);
            ui.desktop(&s, 0.0, 0.0);
            let (w, h) = (146.0, 50.0);
            ui.small_card(&s, [s.a[0] + (s.a[2] - w) / 2.0, s.a[1] + (s.a[3] - h) / 2.0, w, h], ALL[i], light, model);
            ui.label(names[i], STRONG.centered(), [a[0] + 2.0, a[1] + a[3] - 28.0, a[2] - 4.0, 22.0], ui.colors.text);
        });
        if let Some(i) = new {
            m.settings.card_style = ALL[i];
            m.changed();
        }
    });
    ui.group(m.t("3D device"), |ui| {
        ui.row(m.t("How the 3D device is drawn"), m.t("For all of them. Each type and each device can have its own."), [0.0; 2]);
        let at = STYLES.iter().position(|s| *s == m.settings.model_style);
        let about = [m.t("Real materials"), m.t("Like an old console"), m.t("Soft and matte"), m.t("Lines of light")];
        let names = style_names(m);
        let new = ui.tiles("model style", 4, 4, 144.0, at, |ui, i, a| {
            let c = ui.colors;
            style_picture(ui, STYLES[i], [a[0] + 7.0, a[1] + 7.0, a[2] - 14.0, 86.0]);
            ui.label(names[i], STRONG.centered(), [a[0], a[1] + 97.0, a[2], 20.0], c.text);
            ui.label(about[i], SMALL.centered(), [a[0] + 4.0, a[1] + 116.0, a[2] - 8.0, 20.0], c.soft);
        });
        if let Some(i) = new {
            m.settings.model_style = STYLES[i];
            m.changed();
        }
    });
    ui.group(m.t("Size"), |ui| {
        let names = [m.t("Compact"), m.t("Large")];
        ui.row(m.t("Shape"), m.t("Compact is a strip; large shows the device above its name."), [0.0; 2]);
        let model = model_of(m.shown, m.settings.model_style);
        let new = ui.tiles("size", 2, 2, 124.0, Some((m.settings.card_size == CardSize::Large) as usize), |ui, i, a| {
            let s = Screen::new([a[0] + 7.0, a[1] + 7.0, a[2] - 14.0, a[3] - 38.0], 8.0);
            ui.desktop(&s, 0.0, 0.0);
            let [w, h] = [[164.0, 56.0], [66.0, 76.0]][i];
            ui.small_card(&s, [s.a[0] + (s.a[2] - w) / 2.0, s.a[1] + (s.a[3] - h) / 2.0, w, h], m.settings.card_style, light, model);
            ui.label(names[i], STRONG.centered(), [a[0], a[1] + a[3] - 28.0, a[2], 22.0], ui.colors.text);
        });
        if let Some(i) = new {
            m.settings.card_size = [CardSize::Compact, CardSize::Large][i];
            m.changed();
        }
        let a = ui.row(m.t("Scale"), &format!("{} %", m.settings.card_scale), [260.0, 28.0]);
        if let Some(v) = ui.slider("scale", a, (m.settings.card_scale as f32 - 70.0) / 90.0, 5.0 / 90.0) {
            // In steps of five, so that a round number is easy to meet.
            let v = 70 + (v * 18.0).round() as u32 * 5;
            if v != m.settings.card_scale {
                (m.settings.card_scale, m.dirty) = (v, true);
            }
        }
    });
}

const PLACES: [Position; 6] = [Position::TopLeft, Position::TopCenter, Position::TopRight, Position::BottomLeft, Position::BottomCenter, Position::BottomRight];

fn place_name(m: &Model) -> &'static str {
    match m.settings.position {
        Position::TopLeft => m.t("Top left"),
        Position::TopCenter => m.t("Top center"),
        Position::TopRight => m.t("Top right"),
        Position::BottomLeft => m.t("Bottom left"),
        Position::BottomCenter => m.t("Bottom center"),
        Position::BottomRight => m.t("Bottom right"),
        Position::Custom => m.t("Your own place"),
    }
}

/// How high Windows' taskbar is on the small screen.
const TASKBAR: f32 = 44.0;

/// A small screen on which the card can be put down with the hand.
fn pad(ui: &mut Ui, m: &mut Model, a: Area) {
    let c = ui.colors;
    // The taskbar is below the area where notifications go.
    let k = ((a[3] - 26.0) / (m.work[1] + TASKBAR)).min(a[2] / m.work[0]);
    let (w, h) = (m.work[0] * k, m.work[1] * k);
    let screen = [a[0] + (a[2] - w) / 2.0, a[1] + 6.0, w, h];
    let desk = Screen::new([screen[0], screen[1], w, h + TASKBAR * k], 7.0);
    let below = screen[1] + desk.a[3];
    ui.fill([a[0] + a[2] / 2.0 - 22.0, below, 44.0, 16.0], 0.0, c.text, 0.4);
    ui.fill([a[0] + a[2] / 2.0 - 48.0, below + 14.0, 96.0, 4.0], 2.0, c.text, 0.4);
    ui.fill([screen[0] - 6.0, screen[1] - 6.0, w + 12.0, desk.a[3] + 12.0], 12.0, rgb(0x101014), 1.0);
    ui.desktop(&desk, TASKBAR * k, 1.0);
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
    ui.fill([lifted[0], lifted[1] + 1.0 + 3.0 * grow, lifted[2], lifted[3]], 9.0, rgb(0), 0.12 + 0.16 * grow);
    ui.small_card(&desk, lifted, m.settings.card_style, m.look.theme == crate::look::Theme::Light, model_of(m.shown, m.settings.model_style));
    ui.ring(t.focused, lifted, 6.0);
    if let Some((dx, dy)) = ui.arrows(t.focused) {
        let i = PLACES.iter().position(|p| *p == m.settings.position).unwrap_or(5) as i32;
        let (col, row) = ((i % 3 + dx).clamp(0, 2), (i / 3 + dy).clamp(0, 1));
        (m.settings.position, m.dirty) = (PLACES[(row * 3 + col) as usize], true);
    }
}

fn position(ui: &mut Ui, m: &mut Model) {
    ui.paragraph(m.t("Drag the notification on the small screen, or click one of the six places. Let go anywhere else and that is your own place."));
    ui.group("", |ui| {
        let place = m.t("Place it on the real screen");
        let size = ui.button_size(place);
        let a = ui.row(place_name(m), m.t("Where notifications appear now."), size);
        if ui.button("place", place, a, false) {
            m.ask = Some(Ask::Place);
        }
        ui.row(m.t("With more than one monitor"), m.t("Which one shows the notification."), [0.0; 2]);
        let names = [m.t("The main one"), m.t("The one with the mouse")];
        let (style, light) = (m.settings.card_style, m.look.theme == crate::look::Theme::Light);
        let new = ui.tiles("monitor", 2, 2, 116.0, Some((m.settings.monitor == MonitorChoice::Cursor) as usize), |ui, i, a| {
            // Two monitors; the mouse is on the second one.
            for k in 0..2 {
                let s = Screen::new([a[0] + a[2] / 2.0 + if k == 0 { -108.0 } else { 8.0 }, a[1] + 12.0, 100.0, 58.0], 5.0);
                let c = ui.colors.text;
                ui.fill([s.a[0] + 42.0, s.a[1] + 58.0, 16.0, 8.0], 0.0, c, 0.45);
                ui.fill([s.a[0] + 32.0, s.a[1] + 65.0, 36.0, 3.0], 1.5, c, 0.45);
                ui.fill([s.a[0] - 3.0, s.a[1] - 3.0, 106.0, 64.0], 7.0, rgb(0x101014), 1.0);
                ui.desktop(&s, 7.0, 0.0);
                if k == 1 {
                    ui.label("\u{e962}", Type::sign(15), [s.a[0] + 10.0, s.a[1] + 8.0, 20.0, 20.0], rgb(0xffffff));
                }
                if k == i {
                    ui.small_card(&s, [s.a[0] + 45.0, s.a[1] + 30.0, 52.0, 18.0], style, light, model_of(Kind::Buds, ModelStyle::Premium));
                }
            }
            ui.label(names[i], STRONG.centered(), [a[0], a[1] + 86.0, a[2], 22.0], ui.colors.text);
        });
        if let Some(i) = new {
            (m.settings.monitor, m.dirty) = ([MonitorChoice::Primary, MonitorChoice::Cursor][i], true);
        }
    });
}

fn sounds(ui: &mut Ui, m: &mut Model) {
    ui.group("", |ui| {
        ui.mark("\u{e767}", 0xe0527a);
        if ui.toggle("sound", m.t("Sound"), m.t("A short sound with each notification."), m.settings.sound) {
            (m.settings.sound, m.dirty) = (!m.settings.sound, true);
        }
        let a = ui.row(m.t("Volume"), &format!("{} %", m.settings.volume), [260.0, 28.0]);
        let before = m.settings.volume;
        if let Some(v) = ui.slider("volume", a, before as f32 / 100.0, 0.05) {
            m.settings.volume = (v * 100.0).round() as u32;
            (m.dirty, m.replay) = (m.dirty || m.settings.volume != before, false);
        }
        let hear = m.t("Listen");
        let size = ui.button_size(hear);
        let a = ui.row(m.t("Try it"), m.t("At this volume, with the device above."), size);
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
    ui.paragraph(m.t("To give a type of device or one of your devices its own sound, open it under Device types or My devices."));
}

fn sound_name(m: &Model, s: Sound) -> &'static str {
    match s {
        Sound::Auto => m.t("Automatic"),
        Sound::Clay => m.t("Clay"),
        Sound::Chime => m.t("Chime"),
        Sound::Glass => m.t("Glass"),
        Sound::Marimba => m.t("Marimba"),
        Sound::Harp => m.t("Harp"),
        Sound::Drops => m.t("Drops"),
        Sound::Soft => m.t("Soft"),
        Sound::Retro => m.t("Retro"),
        Sound::Hologram => m.t("Hologram"),
        Sound::None => m.t("No sound"),
    }
}

/// The gallery of sounds: a click chooses one and plays it. `like` is the choice "as for all", where there is one.
fn gallery(ui: &mut Ui, m: &mut Model, leaving: bool, now: Option<Sound>, like: Option<&'static str>) -> Option<Option<Sound>> {
    let title = if leaving { m.t("When it leaves") } else { m.t("When it arrives") };
    let mut chosen = None;
    let kind = m.subject().0;
    ui.group(title, |ui| {
        let about = if leaving && !m.settings.tells_leaving() {
            m.t("Only heard if you turn on the notification for leaving devices, under When to tell me.")
        } else {
            m.t("Click one to hear it. Automatic plays chimes for earbuds and clay for the rest.")
        };
        ui.row("", about, [0.0; 2]);
        let first = like.is_some() as usize;
        let at = now.and_then(|n| SOUNDS.iter().position(|s| *s == n)).map(|i| i + first).or(like.map(|_| 0));
        let names: Vec<&str> = like.into_iter().chain(SOUNDS.iter().map(|s| sound_name(m, *s))).collect();
        let new = ui.tiles(if leaving { "sound out" } else { "sound in" }, names.len(), 4, 58.0, at, |ui, i, a| {
            let c = ui.colors;
            let glyph = if like.is_some() && i == 0 { "\u{e8ab}" } else if i == names.len() - 1 { "\u{e74f}" } else { "\u{e768}" };
            ui.label(glyph, Type::sign(14), [a[0] + 10.0, a[1], 20.0, a[3]], if at == Some(i) { c.accent } else { c.soft });
            let shape = i.checked_sub(first).and_then(|i| sound::shape(SOUNDS[i], leaving));
            ui.label(names[i], BODY, [a[0] + 38.0, a[1] + 4.0, a[2] - 44.0, if shape.is_some() { 28.0 } else { a[3] - 8.0 }], c.text);
            for (k, v) in shape.into_iter().flatten().enumerate() {
                let h = 2.5 + *v as f32 / 100.0 * 17.0;
                ui.fill([a[0] + 38.0 + k as f32 * 5.0, a[1] + 41.0 - h / 2.0, 3.0, h], 1.5, if at == Some(i) { c.accent } else { c.text }, if at == Some(i) { 1.0 } else { 0.35 });
            }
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
    [m.t("Premium"), m.t("Retro"), m.t("Clay"), m.t("Hologram")]
}

/// The gamepad in one of the styles, on a dark ground in every theme: lines of light are not seen on white.
fn style_picture(ui: &mut Ui, style: ModelStyle, a: Area) {
    ui.fill(a, 8.0, rgb(0x23263a), 1.0);
    ui.device(model_of(Kind::Gamepad, style), a, 1.0);
}

fn kinds(ui: &mut Ui, m: &mut Model) {
    ui.paragraph(m.t("Give each type its own style, color and sounds, or turn its notifications off. Click one to open it."));
    const COLUMNS: usize = 4;
    const GAP: f32 = 12.0;
    let (w, line) = ((ui.w - GAP * (COLUMNS - 1) as f32) / COLUMNS as f32, 20.0 * ui.text_scale.max(1.0));
    let h = 90.0 + 2.0 * line;
    let (mut open, top) = (None, ui.y);
    for (i, kind) in Kind::ALL.iter().enumerate() {
        let a = [ui.x + (i % COLUMNS) as f32 * (w + GAP), top + (i / COLUMNS) as f32 * (h + GAP), w, h];
        let own = m.settings.kinds.get(kind.id());
        let off = own.is_some_and(|c| c.show == Some(false));
        let about = match own {
            Some(_) if off => m.t("Without notifications"),
            Some(_) => m.t("Customized"),
            None => m.t("As for all"),
        };
        let (one, c) = (id(("kind", i)), ui.colors);
        let t = ui.touch(one, a, true);
        let (over, press) = (ui.anim(id((one, 0)), t.over as u8 as f32, 0.2), ui.anim(id((one, 1)), t.held as u8 as f32, 0.12));
        let b = [a[0] + 2.0 * press, a[1] + 2.0 * press, w - 4.0 * press, h - 4.0 * press];
        ui.fill(b, 14.0, c.card, 1.0);
        ui.fill(b, 14.0, c.control, 0.8 * over);
        // It comes a little nearer under the mouse.
        let near = 4.0 * over;
        ui.device(model_of(*kind, ModelStyle::Premium), [b[0], b[1] + 6.0 - near, b[2], 78.0 + near], if off { 0.35 } else { 1.0 });
        ui.label(m.lang.kind(*kind), STRONG.centered(), [b[0] + 6.0, b[1] + 84.0, b[2] - 12.0, line], c.text);
        ui.label(about, SMALL.centered(), [b[0] + 6.0, b[1] + 83.0 + line, b[2] - 12.0, line], if own.is_some() { c.accent } else { c.soft });
        ui.ring(t.focused, b, 14.0);
        if t.clicked {
            open = Some(*kind);
        }
    }
    ui.y = top + Kind::ALL.len().div_ceil(COLUMNS) as f32 * (h + GAP) + 8.0;
    if let Some(k) = open {
        m.open(Detail::Kind(k));
        ui.rewind();
    }
}

/// Whether it was opened, and whether its switch, if it has one, was used.
fn list_row(ui: &mut Ui, key: (&str, usize), kind: Kind, name: &str, about: &str, lit: bool, on: Option<bool>) -> (bool, bool) {
    let h = 60.0 * ui.text_scale.max(1.0);
    let a = [ui.x + 8.0, ui.y, ui.w - 16.0, h];
    let c = ui.colors;
    let one = id(("row", key));
    let beside = if on.is_some() { 66.0 } else { 0.0 };
    let t = ui.touch(one, [a[0], a[1], a[2] - beside, h], true);
    let over = ui.anim(id((one, 0)), if t.held { 1.0 } else if t.over { 0.6 } else { 0.0 }, 0.15);
    ui.fill(a, 10.0, c.control, over);
    ui.device(model_of(kind, ModelStyle::Premium), [a[0] + 4.0, a[1] + 4.0, 52.0, h - 8.0], if on == Some(false) { 0.4 } else { 1.0 });
    let right = ui.measure(about, SMALL, 300.0)[0].ceil() + 4.0;
    ui.label(name, STRONG, [a[0] + 66.0, a[1], a[2] - 66.0 - right - 44.0 - beside, h], c.text);
    ui.label(about, SMALL, [a[0] + a[2] - right - 34.0 - beside, a[1], right, h], if lit { c.text } else { c.soft });
    ui.label("\u{e76c}", Type::sign(11), [a[0] + a[2] - 28.0 - beside, a[1], 18.0, h], c.soft);
    ui.ring(t.focused, a, 10.0);
    let used = on.is_some_and(|on| ui.switch(id((one, "switch")), [a[0] + a[2] - 56.0, a[1] + h / 2.0 - 13.0, 46.0, 26.0], on));
    ui.y += h;
    (t.clicked, used)
}

fn devices(ui: &mut Ui, m: &mut Model) {
    ui.paragraph(m.t("Your paired Bluetooth devices and what is plugged in now. The switch turns the notifications of that one device on or off. Open a device to give it a name, a style and sounds of its own."));
    let mut all = m.devices();
    let twins = m.twins(&all);
    let hidden = |m: &Model, s: &Seen| !s.connected && m.settings.devices.get(&s.device.key).is_some_and(|c| c.hidden);
    let any_hidden = all.iter().any(|s| hidden(m, s));
    if !m.all_devices {
        all.retain(|s| !hidden(m, s));
    }
    if all.iter().any(|s| twins.contains_key(&s.device.key)) {
        ui.paragraph(m.t("Two devices with the same name? The number tells them apart. Connect only one of them to see which it is: it moves up to Connected now. Then open it and give it a name."));
    }
    let (mut open, mut muted) = (None, None);
    if all.is_empty() {
        ui.group("", |ui| _ = ui.row(m.t("Nothing yet"), m.t("Pair a device in Windows or plug one in, and it will show up here."), [0.0; 2]));
    }
    let parts = [(true, m.t("Connected now")), (false, m.t("Not connected"))];
    for (connected, title) in parts {
        let some: Vec<&Seen> = all.iter().filter(|s| s.connected == connected).collect();
        if some.is_empty() {
            continue;
        }
        ui.group(title, |ui| {
            ui.block(0.0);
            for (i, s) in some.iter().enumerate() {
                let (d, own) = (&s.device, m.settings.devices.get(&s.device.key));
                let on = m.settings.chosen(m.kind(d).id(), Some(&d.key)).show;
                let about = match (d.battery, &d.volume) {
                    _ if hidden(m, s) => m.t("Hidden").to_string(),
                    _ if !on => m.t("Without notifications").to_string(),
                    (Some(b), _) => format!("{} {b} %", m.t("Battery")),
                    (_, Some(v)) => v.root.trim_end_matches('\\').into(),
                    _ if own.is_some() => m.t("Customized").into(),
                    _ => m.lang.kind(m.kind(d)).into(),
                };
                let name = twins.get(&d.key).map_or_else(|| m.name(d), |i| format!("{} ({i})", m.name(d)));
                let (opened, switched) = list_row(ui, (if connected { "here" } else { "away" }, i), m.kind(d), &name, &about, own.is_some(), Some(on));
                if opened {
                    open = Some(d.key.clone());
                }
                if switched {
                    muted = Some((d.key.clone(), m.kind(d)));
                }
            }
            ui.y += 8.0;
        });
    }
    if any_hidden {
        ui.group("", |ui| {
            if ui.toggle("all devices", m.t("Show the hidden ones too"), m.t("Open one of them to put it back into the list."), m.all_devices) {
                m.all_devices = !m.all_devices;
                ui.again = true;
            }
        });
    }
    if let Some((key, kind)) = muted {
        m.mute(&key, kind);
        ui.again = true;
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
    let like = if matches!(d, Detail::Kind(_)) { m.t("As for all") } else { m.t("As its type") };
    let mut new = choice.clone();
    ui.group("", |ui| {
        let shown = m.settings.chosen(kind.id(), if let Detail::Device(key) = d { Some(key) } else { None }).show;
        if ui.toggle("show", m.t("Show its notifications"), m.t("When it is off, it connects without a notification and without a sound."), shown) {
            new.show = Some(!shown);
        }
        if let Detail::Device(key) = d {
            let a = ui.row(m.t("Name"), m.t("Only inside RustyPop. Leave it empty to get the original back."), [270.0, 36.0 * ui.text_scale.max(1.0)]);
            let c = ui.colors;
            let focused = ui.touch(id(FIELD), a, true).focused;
            ui.fill(a, 9.0, c.control, 1.0);
            ui.outline([a[0] + 0.5, a[1] + 0.5, a[2] - 1.0, a[3] - 1.0], 9.0, if focused { 2.0 } else { 1.0 }, if focused { c.accent } else { c.line }, 1.0);
            m.field = Some(a);
            let own = m.device(key).kind;
            if own == Kind::Wired {
                ui.row(m.t("One for all"), m.t("Windows only knows that something is in the socket, not what: all wired headphones share these choices."), [0.0; 2]);
            }
            let auto = format!("{} ({})", m.t("Automatic"), m.lang.kind(own).to_lowercase());
            ui.row(m.t("What it is"), m.t("Pick the right one if RustyPop took it for something else."), [0.0; 2]);
            let names: Vec<&str> = [auto.as_str()].into_iter().chain(Kind::ALL.iter().map(|k| m.lang.kind(*k))).collect();
            let at = choice.kind.as_deref().and_then(Kind::named).and_then(|k| Kind::ALL.iter().position(|x| *x == k)).map_or(0, |i| i + 1);
            if let Some(i) = ui.chips("kind", &names, Some(at)) {
                new.kind = i.checked_sub(1).map(|i| Kind::ALL[i].id().into());
            }
        }
    });
    ui.group(m.t("Look"), |ui| {
        ui.row(m.t("Style"), "", [0.0; 2]);
        let names: Vec<&str> = [like].into_iter().chain(style_names(m)).collect();
        let at = choice.model_style.and_then(|s| STYLES.iter().position(|x| *x == s)).map_or(0, |i| i + 1);
        let general = if matches!(d, Detail::Kind(_)) { m.settings.model_style } else { m.settings.chosen(kind.id(), None).model_style };
        let new_style = ui.tiles("style", 5, 5, 104.0, Some(at), |ui, i, a| {
            let style = i.checked_sub(1).map_or(general, |i| STYLES[i]);
            style_picture(ui, style, [a[0] + 6.0, a[1] + 6.0, a[2] - 12.0, 66.0]);
            ui.label(names[i], SMALL.centered(), [a[0] + 2.0, a[1] + 75.0, a[2] - 4.0, 22.0], ui.colors.text);
        });
        if let Some(i) = new_style {
            new.model_style = i.checked_sub(1).map(|i| STYLES[i]);
        }
        let names = [m.t("Its own"), m.t("Graphite"), m.t("Silver"), m.t("Blue"), m.t("Coral"), m.t("Green"), m.t("Lilac"), m.t("Sand")];
        ui.row(m.t("Color"), "", [0.0; 2]);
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
    if let Detail::Device(key) = d
        && (choice.hidden || !m.seen.iter().any(|s| s.connected && s.device.key == *key))
    {
        ui.group("", |ui| {
            if ui.toggle("hidden", m.t("Hide it from the list"), m.t("For one you no longer have but Windows still remembers. Nothing is deleted, and if it connects it is shown again."), choice.hidden) {
                new.hidden = !choice.hidden;
            }
        });
    }
    let reset = m.t("Undo all of this");
    if !choice.is_empty() {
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

/// How many lines of the log its page shows.
const ENTRIES: usize = 200;

/// 2 for an error in the log, 1 for a warning, 0 for the rest. What the glass says of how it looks at the screen comes with every card, as
/// a warning, and is none.
fn weight(line: &str) -> u8 {
    let mut words = line.split_whitespace().skip(2);
    match (words.next(), words.next()) {
        (Some("ERROR"), _) => 2,
        (Some("WARN"), Some(who)) if who != "glass:" => 1,
        _ => 0,
    }
}

fn help(ui: &mut Ui, m: &mut Model) {
    ui.group(m.t("About"), |ui| {
        ui.row(
            concat!("RustyPop ", env!("CARGO_PKG_VERSION")),
            m.t("It never uses the internet. The names of your devices stay on this PC. The glass background looks at the screen behind the notification only to draw it: nothing is kept."),
            [0.0; 2],
        );
        let see = m.t("What is new");
        let size = ui.button_size(see);
        let a = ui.row(m.t("The changes in this version"), "", size);
        if ui.button("news", see, a, false) {
            (m.news, m.begins, ui.again) = (true, true, true);
        }
    });
    ui.group(m.t("Log"), |ui| {
        ui.row(m.t("What this is for"), m.t("RustyPop writes down here what it does and what goes wrong. If something fails, save a copy and send it to whoever develops RustyPop, with a few words on what happened: it helps to find the fault and to make the program better. It holds neither the names of your devices nor their Bluetooth addresses, and it does not leave this PC unless you send it."), [0.0; 2]);
        let save = m.t("Save");
        let size = ui.button_size(save);
        let about = match &m.copied {
            None => m.t("It goes into your Downloads folder, which then opens.").into(),
            Some(Ok(name)) => format!("{} {name}", m.t("Saved in Downloads:")),
            Some(Err(())) => m.t("The copy could not be saved. Is the disk full?").into(),
        };
        let a = ui.row(m.t("Save a copy"), &about, size);
        if ui.button("save log", save, a, true)
            && let Some(dir) = m.folder()
        {
            let copy = paths::downloads().ok_or_else(|| std::io::ErrorKind::NotFound.into()).and_then(|to| logging::save_copy(&dir, &to));
            m.copied = Some(match copy {
                Ok(path) => {
                    child::show_file(&path);
                    Ok(path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
                }
                Err(e) => {
                    log::error!("the log cannot be copied: {e}");
                    Err(())
                }
            });
            ui.again = true;
        }
        let open = m.t("Open");
        let size = ui.button_size(open);
        let a = ui.row(m.t("Open the file"), m.t("In Notepad, to read or copy all of it."), size);
        if ui.button("open log", open, a, false)
            && let Some(dir) = m.folder()
        {
            child::read_file(&logging::file(&dir));
        }
    });
    ui.group(m.t("The latest entries"), |ui| {
        ui.row("", m.t("The newest is at the top."), [0.0; 2]);
        if let Some(i) = ui.chips("problems", &[m.t("Everything"), m.t("Only problems")], Some(m.problems as usize)) {
            m.problems = i == 1;
            ui.again = true;
        }
        let c = ui.colors;
        let lines: Vec<(&str, Color)> = m.log.iter().map(|l| (l.as_str(), match weight(l) { 2 => c.danger, 1 => c.text, _ => c.soft })).collect();
        let shown: Vec<_> = lines.into_iter().filter(|(l, _)| !m.problems || weight(l) > 0).collect();
        if shown.is_empty() {
            ui.row("", m.t("There is nothing here."), [0.0; 2]);
        } else {
            ui.entries(shown.into_iter());
        }
    });
}

/// How long mice and keyboards may sleep, in minutes: a few short times, then whole hours up to a day.
const NAPS: [u32; 5] = [5, 10, 15, 30, 45];
const LAST_NAP: usize = NAPS.len() + 23;

fn nap(at: usize) -> u32 {
    NAPS.get(at).copied().unwrap_or_else(|| (at - NAPS.len() + 1) as u32 * 60)
}

/// The place of a time on the slider; one written into the file by hand gets the next one.
fn nap_at(minutes: u32) -> usize {
    (0..LAST_NAP).find(|i| nap(*i) >= minutes).unwrap_or(LAST_NAP)
}

fn naps(ui: &mut Ui, m: &mut Model) {
    ui.row(
        m.t("They go to sleep by themselves"),
        m.t("Mice, keyboards and pens disconnect after a while to save their battery, and come back as soon as you touch them. So that you do not get a notification each time, RustyPop only tells you when they were away for long. The same goes for monitors and for small Bluetooth devices whose kind is not known."),
        [0.0; 2],
    );
    let now = m.settings.nap_minutes;
    let time = if now % 60 == 0 { format!("{} h", now / 60) } else { format!("{now} min") };
    let a = ui.row(m.t("Tell me if they were away for more than"), &format!("{time}. {}", m.t("If they come back sooner, no notification appears.")), [260.0, 28.0]);
    let last = LAST_NAP as f32;
    if let Some(v) = ui.slider("naps", a, nap_at(now) as f32 / last, 1.0 / last) {
        let new = nap((v * last).round() as usize);
        if new != now {
            (m.settings.nap_minutes, m.dirty, m.ask) = (new, true, Some(Ask::Nap));
        }
    }
}

/// When something is told, and for how long.
fn notices(ui: &mut Ui, m: &mut Model) {
    ui.group("", |ui| {
        ui.block(0.0);
        const ALL: [Notify; 3] = [Notify::Smart, Notify::Always, Notify::Windows];
        let ways = [
            (m.t("Smart"), m.t("The calm choice. It tells you when something is connected. It says nothing of a mouse, a keyboard or a monitor that only slept for a while, and tells you of disconnections only if you turn that on below.")),
            (m.t("Always"), m.t("It tells you everything: each connection and each disconnection, also of what only slept. Every notification is shown to its end, one after the other. Only right after starting or waking up the PC it is silent.")),
            (m.t("Like Windows"), m.t("It tells you everything too, but at the very moment Windows says it, also on waking up. A new notification cuts off the one on the screen. A device with a bad connection may tell you a lot.")),
        ];
        // The same four moments for each, so that the difference is seen at once.
        let moments = [(Kind::Usb, m.t("One connects")), (Kind::Mouse, m.t("A mouse wakes up")), (Kind::Headset, m.t("One disconnects")), (Kind::Monitor, m.t("The PC wakes up"))];
        let told = [[true, false, m.settings.card_on_disconnect, false], [true, true, true, false], [true; 4]];
        let line = 18.0 * ui.text_scale.max(1.0);
        let new = ui.ways("notify", &ways, ALL.iter().position(|n| *n == m.settings.notify), 52.0 + line, |ui, i, a| {
            let w = a[2] / 4.0;
            for (k, (kind, name)) in moments.iter().enumerate() {
                let (x, on) = (a[0] + k as f32 * w, told[i][k]);
                let c = ui.colors;
                ui.device(model_of(*kind, ModelStyle::Premium), [x + w / 2.0 - 25.0, a[1], 50.0, 50.0], if on { 1.0 } else { 0.35 });
                ui.bell(x + w / 2.0 + 21.0, a[1] + 39.0, on);
                ui.label(name, SMALL.centered(), [x + 2.0, a[1] + 52.0, w - 4.0, line], if on { c.text } else { c.soft });
            }
        });
        if let Some(i) = new {
            (m.settings.notify, m.dirty, m.ask) = (ALL[i], true, Some(Ask::Nap));
            ui.again = true;
        }
    });
    let always = m.settings.notify != Notify::Smart;
    ui.group(m.t("Also tell me"), |ui| {
        ui.mark("\u{e851}", 0xe07a2c);
        if ui.toggle("low", m.t("When a battery runs low"), m.t("Once, at 20 %. Only for devices that tell Windows how full they are."), m.settings.low_battery_alert) {
            (m.settings.low_battery_alert, m.dirty) = (!m.settings.low_battery_alert, true);
        }
        // The others do so anyway.
        if !always {
            ui.mark("\u{e8cd}", 0xd2504a);
        }
        if !always && ui.toggle("leaves", m.t("When a device disconnects"), m.t("Mice, keyboards and pens that go to sleep are never told."), m.settings.card_on_disconnect) {
            (m.settings.card_on_disconnect, m.dirty) = (!m.settings.card_on_disconnect, true);
        }
    });
    if !always {
        ui.group(m.t("Bluetooth mice and keyboards"), |ui| naps(ui, m));
    }
    ui.group(m.t("Time"), |ui| {
        ui.row(m.t("How long it stays"), m.t("It never leaves while the mouse is on it. A click opens the device's settings or the drive."), [0.0; 2]);
        let names: Vec<String> = DURATIONS.iter().map(|s| if *s == 0 { m.t("Until I close it").into() } else { format!("{s} s") }).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        if let Some(i) = ui.chips("duration", &names, DURATIONS.iter().position(|s| *s == m.settings.duration_seconds)) {
            (m.settings.duration_seconds, m.dirty) = (DURATIONS[i], true);
        }
    });
}

fn general(ui: &mut Ui, m: &mut Model) {
    ui.group("", |ui| {
        ui.mark("\u{e7e8}", 0x3a9a5c);
        if ui.toggle("startup", m.t("Start with Windows"), m.t("RustyPop opens by itself when you sign in."), m.autostart) {
            let done = if m.autostart { autostart::remove(autostart::name()) } else { autostart::add(autostart::name()).inspect_err(|e| log::error!("the startup entry cannot be written: {e}")).is_ok() };
            if done {
                m.autostart = !m.autostart;
            }
        }
        ui.mark("\u{e70d}", 0x2f7fe6);
        if ui.toggle("tray", m.t("Show the icon in the system tray"), m.t("It is the small RustyPop icon in the taskbar, next to the time. Notifications keep appearing without it. To come back to these settings, open RustyPop again."), m.settings.tray_icon) {
            (m.settings.tray_icon, m.dirty, m.ask) = (!m.settings.tray_icon, true, Some(Ask::Tray));
        }
        // The corner of the screen it is about.
        let a = ui.block(58.0);
        let seen = ui.anim(id("tray seen"), m.settings.tray_icon as u8 as f32, 0.35).clamp(0.0, 1.0);
        ui.desktop(&Screen::new(a, 10.0), 32.0, seen);
        // Without the icon there is no menu to end it from.
        if !m.settings.tray_icon {
            let quit = m.t("Quit");
            let size = ui.button_size(quit);
            let a = ui.row(m.t("Quit RustyPop"), m.t("No more notifications until you open it again."), size);
            if ui.button("quit", quit, a, false) {
                m.ask = Some(Ask::Quit);
            }
        }
    });
    ui.group(m.t("Language"), |ui| {
        ui.row("", m.t("Automatic uses the language of rustyfiles or Windows."), [0.0; 2]);
        let langs: Vec<Lang> = Lang::all().collect();
        let names: Vec<&str> = [m.t("Automatic")].into_iter().chain(langs.iter().map(|l| l.name())).collect();
        let now = m.settings.language.as_deref().and_then(Lang::named).and_then(|n| langs.iter().position(|l| *l == n));
        if let Some(i) = ui.chips("language", &names, Some(now.map_or(0, |i| i + 1))) {
            m.speak(i.checked_sub(1).map(|i| langs[i]));
            ui.again = true;
        }
    });
    ui.group(m.t("Performance"), |ui| {
        ui.mark("\u{ec4a}", 0x8a63e8);
        ui.row(m.t("Frames per second"), m.t("30 spares the battery and the graphics card. Automatic uses 30 on battery and 60 when plugged in."), [0.0; 2]);
        const RATES: [FrameRate; 3] = [FrameRate::Sixty, FrameRate::Thirty, FrameRate::Auto];
        if let Some(i) = ui.chips("frames", &["60", "30", m.t("Automatic")], RATES.iter().position(|r| *r == m.settings.frame_rate)) {
            (m.settings.frame_rate, m.dirty) = (RATES[i], true);
        }
    });
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn model() -> Model {
        Model {
            settings: Settings { welcomed: true, ..Settings::default() },
            file: None,
            look: Look::of_windows(Some("dark")),
            lang: Lang::named("es").unwrap(),
            page: Page::Card,
            detail: None,
            shown: Kind::Buds,
            seen: vec![],
            autostart: false,
            welcome: false,
            news: false,
            begins: true,
            player: Player::default(),
            dirty: false,
            failed: false,
            log: vec![],
            problems: false,
            all_devices: false,
            copied: None,
            replay: false,
            field: None,
            ask: None,
            work: [1536.0, 824.0],
        }
    }

    #[test]
    fn only_what_went_wrong_is_a_problem() {
        let weights = ["ERROR no", "WARN  hm", "WARN  glass: screen capture", "INFO  ERROR", ""].map(|l| weight(&format!("2026-12-29 13:20:24 {l}")));
        assert_eq!(weights, [2, 1, 0, 0, 0]);
    }

    #[test]
    fn every_time_for_naps_has_its_place() {
        assert_eq!((nap(3), nap(5), nap(LAST_NAP)), (30, 60, 24 * 60));
        assert!((0..=LAST_NAP).all(|i| nap_at(nap(i)) == i));
        assert_eq!((nap(nap_at(50)), nap(nap_at(1))), (60, 5));
    }

    #[test]
    fn a_language_is_shown_at_once_and_kept() {
        let mut m = model();
        m.speak(Some(Lang::ENGLISH));
        assert_eq!((m.t("Continue"), m.settings.language.as_deref(), m.ask.take()), ("Continue", Some("en"), Some(Ask::Language)));
        m.speak(None);
        assert_eq!(m.settings.language, None);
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
    fn two_of_the_same_are_told_apart_and_muted_one_by_one() {
        let mut m = model();
        let buds = |key: &str, connected| Seen { connected, device: Device { key: key.into(), name: Some("Buds".into()), kind: Kind::Buds, ..Device::default() } };
        m.seen = vec![buds("b", true), buds("a", false)];
        let twins = m.twins(&m.devices());
        assert_eq!((twins["a"], twins["b"]), (1, 2));
        m.mute("b", Kind::Buds);
        let shown = |m: &Model, key| m.settings.chosen("buds", Some(key)).show;
        assert!(shown(&m, "a") && !shown(&m, "b"));
        m.save();
        // Away, it is still known by what it was.
        m.seen.clear();
        let d = m.device("b");
        assert_eq!((m.name(&d).as_str(), m.kind(&d)), ("Buds", Kind::Buds));
        m.mute("b", Kind::Buds);
        m.save();
        assert!(m.settings.devices.is_empty(), "nothing is left behind");
        // Named, there are no twins any more.
        m.seen = vec![buds("a", false), buds("b", true)];
        m.detail = Some(Detail::Device("a".into()));
        m.rename("Gym");
        assert!(m.twins(&m.devices()).is_empty());
    }

    #[test]
    fn a_device_that_is_away_is_still_listed_when_it_has_choices() {
        let mut m = model();
        m.settings.devices.insert("x".into(), Choice { name: Some("Disco".into()), kind: Some("ssd".into()), ..Choice::default() });
        let all = m.devices();
        assert_eq!((all.len(), all[0].connected, m.name(&all[0].device).as_str(), m.kind(&all[0].device)), (1, false, "Disco", Kind::Ssd));
    }
}
