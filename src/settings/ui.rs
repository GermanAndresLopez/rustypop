//! The controls of the settings window. A page is a function that puts them down one after the other, each time the window is drawn; what
//! has to last between two drawings (springs, focus, what is held) is kept here by the control's id.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_PROPERTIES1, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_ROUNDED_RECT, ID2D1Bitmap1,
    ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_WEIGHT, DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_METRICS, DWRITE_WORD_WRAPPING_WRAP, IDWriteTextFormat, IDWriteTextLayout,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_END, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SPACE, VK_TAB, VK_UP};
use windows::core::Result;
use windows_numerics::Vector2;

use super::drawings::Desk;
use crate::card::Area;
use crate::card::anim::Spring;
use crate::card::gpu::{Gpu, has_font, text_format};
use crate::look::{Color, Look, Theme};

pub type Id = u64;

pub fn id(of: impl Hash) -> Id {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    h.finish()
}

#[derive(Clone, Copy, Debug)]
pub enum Event {
    Move(f32, f32),
    Leave,
    Down(f32, f32),
    Up(f32, f32),
    /// Logical pixels to scroll down.
    Wheel(f32),
    /// The key, and whether Shift is held.
    Key(u16, bool),
}

/// What happened since the last drawing: at most one press, release or key.
#[derive(Default)]
struct Input {
    mouse: Option<(f32, f32)>,
    down: bool,
    pressed: bool,
    released: bool,
    wheel: f32,
    key: Option<(u16, bool)>,
}

/// The window's colours, all opaque where they are a ground.
#[derive(Clone, Copy)]
pub struct Colors {
    pub ground: Color,
    pub side: Color,
    pub card: Color,
    pub text: Color,
    pub soft: Color,
    pub line: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub danger: Color,
    /// The ground of a control at rest.
    pub control: Color,
}

fn over(top: Color, ground: Color) -> Color {
    let mix = |t: u8, g: u8| ((t as u32 * top.a as u32 + g as u32 * (255 - top.a as u32)) / 255) as u8;
    Color { r: mix(top.r, ground.r), g: mix(top.g, ground.g), b: mix(top.b, ground.b), a: 255 }
}

/// From one colour to another.
pub fn between(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t) as u8;
    Color { r: mix(a.r, b.r), g: mix(a.g, b.g), b: mix(a.b, b.b), a: mix(a.a, b.a) }
}

impl Colors {
    pub fn of(look: &Look) -> Colors {
        let grey = |v: u8| Color { r: v, g: v, b: v, a: 255 };
        let c = &look.colors;
        // The ground of the file is thin where Windows' materials are to be seen through it; this window is always solid.
        let ground = over(c.window, grey(match look.theme { Theme::Light => 0xf3, Theme::Dark => 0x20, Theme::Black => 0 }));
        let ink = if look.theme == Theme::Light { grey(0) } else { grey(255) };
        let part = |a: u8| Color { a, ..ink };
        Colors {
            ground,
            side: over(part(if look.theme == Theme::Light { 8 } else { 9 }), ground),
            card: over(c.card, ground),
            text: c.text,
            soft: c.text_secondary,
            line: part(26),
            accent: look.accent,
            on_accent: readable_on(look.accent, c.accent_text),
            danger: c.danger,
            control: part(if look.theme == Theme::Light { 18 } else { 24 }),
        }
    }
}

/// The colour of the file, unless it cannot be read on this accent.
fn readable_on(accent: Color, wanted: Color) -> Color {
    let light = |c: Color| 0.299 * c.r as f32 + 0.587 * c.g as f32 + 0.114 * c.b as f32;
    if (light(accent) - light(wanted)).abs() > 120.0 {
        wanted
    } else if light(accent) > 140.0 {
        Color { r: 0, g: 0, b: 0, a: 230 }
    } else {
        Color { r: 255, g: 255, b: 255, a: 255 }
    }
}

/// How a text is set.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Type {
    /// Tenths of a logical pixel.
    size: u32,
    weight: i32,
    wrap: bool,
    centered: bool,
    glyph: bool,
}

const fn type_of(size: u32, weight: i32) -> Type {
    Type { size, weight, wrap: false, centered: false, glyph: false }
}

pub const TITLE: Type = type_of(260, 700);
pub const HEAD: Type = type_of(145, 600);
pub const BODY: Type = type_of(145, 400);
pub const STRONG: Type = type_of(145, 600);
pub const SMALL: Type = type_of(125, 400);

impl Type {
    pub const fn wrapped(self) -> Type {
        Type { wrap: true, ..self }
    }
    pub const fn centered(self) -> Type {
        Type { centered: true, ..self }
    }
    /// A sign of Windows' icon font.
    pub const fn sign(size: u32) -> Type {
        Type { glyph: true, centered: true, ..type_of(size * 10, 400) }
    }
}

struct Line {
    layout: IDWriteTextLayout,
    size: [f32; 2],
}

#[derive(Clone, Copy, Default)]
pub struct Touch {
    pub over: bool,
    /// Pressed, with the mouse still on it.
    pub held: bool,
    /// Pressed, wherever the mouse has gone.
    pub dragged: bool,
    pub clicked: bool,
    pub focused: bool,
}

pub struct Ui {
    pub gpu: Gpu,
    brush: ID2D1SolidColorBrush,
    font: String,
    signs: &'static str,
    /// The size of the text, 1 is the usual.
    pub text_scale: f32,
    pub colors: Colors,
    /// Windows' animations are off.
    pub still: bool,
    formats: HashMap<Type, IDWriteTextFormat>,
    lines: HashMap<u64, Rc<Line>>,
    input: Input,
    active: Option<Id>,
    grab: (f32, f32),
    pub focus: Option<Id>,
    /// The focus is shown only to who uses the keyboard.
    pub keyboard: bool,
    order: Vec<(Id, Area, bool)>,
    springs: HashMap<Id, Spring>,
    heights: HashMap<Id, f32>,
    /// Something is on its way: draw again.
    pub moving: bool,
    /// What was drawn is already out of date: draw again before anybody sees it.
    pub again: bool,
    clip: Option<Area>,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    first: bool,
    scroll: Spring,
    scrolled: Option<Area>,
    logo: Option<ID2D1Bitmap1>,
    /// The desktop on which notifications are shown, and the pictures of the devices.
    pub desk: Option<Desk>,
    pub models: Option<ID2D1Bitmap1>,
    /// The badge of the next row.
    mark: Option<(&'static str, u32)>,
}

const PAD: f32 = 18.0;
const WIDEST_TILE: f32 = 240.0;

impl Ui {
    pub fn new(gpu: Gpu, look: &Look, still: bool) -> Result<Ui> {
        // SAFETY: a creation call on a live context.
        let brush = unsafe { gpu.d2d.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)? };
        let signs = if has_font(&gpu, "Segoe Fluent Icons")? { "Segoe Fluent Icons" } else { "Segoe MDL2 Assets" };
        let mut ui = Ui {
            gpu,
            brush,
            font: String::new(),
            signs,
            text_scale: 1.0,
            colors: Colors::of(look),
            still,
            formats: HashMap::new(),
            lines: HashMap::new(),
            input: Input::default(),
            active: None,
            grab: (0.0, 0.0),
            focus: None,
            keyboard: false,
            order: vec![],
            springs: HashMap::new(),
            heights: HashMap::new(),
            moving: false,
            again: false,
            clip: None,
            x: 0.0,
            y: 0.0,
            w: 0.0,
            first: true,
            scroll: Spring::new(0.0, 0.22),
            scrolled: None,
            logo: None,
            desk: None,
            models: None,
            mark: None,
        };
        ui.set_look(look);
        Ok(ui)
    }

    pub fn set_look(&mut self, look: &Look) {
        self.colors = Colors::of(look);
        self.font.clone_from(&look.font);
        self.text_scale = (look.text_percent as f32 / 100.0).clamp(0.8, 1.5);
        self.formats.clear();
        self.lines.clear();
        self.heights.clear();
    }

    /// Takes one event; false when the next one has to wait for the next drawing.
    pub fn take(&mut self, event: Event) -> bool {
        let i = &mut self.input;
        match event {
            Event::Move(x, y) => i.mouse = Some((x, y)),
            Event::Leave => i.mouse = None,
            Event::Wheel(by) => i.wheel += by,
            Event::Down(x, y) => (i.mouse, i.down, i.pressed) = (Some((x, y)), true, true),
            Event::Up(x, y) => (i.mouse, i.down, i.released) = (Some((x, y)), false, true),
            Event::Key(k, shift) => i.key = Some((k, shift)),
        }
        matches!(event, Event::Move(..) | Event::Leave | Event::Wheel(_))
    }

    /// Whether a mouse button is held: what it changes is not final yet.
    pub fn held(&self) -> bool {
        self.input.down
    }

    pub fn begin(&mut self, dt: f32) {
        (self.moving, self.again) = (false, false);
        self.order.clear();
        self.scrolled = None;
        for s in self.springs.values_mut().chain([&mut self.scroll]) {
            if self.still {
                (s.value, s.speed) = (s.target, 0.0);
            }
            if !s.at_rest() {
                s.step(dt);
                self.moving = true;
            }
        }
    }

    pub fn end(&mut self) {
        if let Some((key, shift)) = self.input.key.take()
            && key == VK_TAB.0
            && !self.order.is_empty()
        {
            let (n, at) = (self.order.len(), self.order.iter().position(|o| Some(o.0) == self.focus));
            let to = match at {
                None if shift => n - 1,
                None => 0,
                Some(i) if shift => (i + n - 1) % n,
                Some(i) => (i + 1) % n,
            };
            let (id, a, scrolls) = self.order[to];
            (self.focus, self.keyboard, self.again) = (Some(id), true, true);
            if let (true, Some(v)) = (scrolls, self.scrolled) {
                self.scroll.target += (a[1] - 12.0 - v[1]).min(0.0) + (a[1] + a[3] + 12.0 - v[1] - v[3]).max(0.0);
            }
        }
        if self.input.released {
            self.active = None;
        }
        (self.input.pressed, self.input.released, self.input.wheel) = (false, false, 0.0);
        if self.lines.len() > 600 {
            self.lines.clear();
        }
    }

    /// Follows `target` on a spring that starts where it is.
    pub fn anim(&mut self, id: Id, target: f32, response: f32) -> f32 {
        let s = self.springs.entry(id).or_insert_with(|| Spring::new(target, response));
        if s.target != target {
            s.target = target;
            if self.still {
                s.value = target;
            } else {
                self.moving = true;
            }
        }
        s.value
    }

    /// Puts a spring somewhere at once: a hand holds it.
    pub fn hold(&mut self, id: Id, value: f32) {
        self.springs.entry(id).and_modify(|s| (s.value, s.target, s.speed) = (value, value, 0.0));
    }

    /// The key, if this control has the focus and it was one of `keys`.
    fn key(&mut self, focused: bool, keys: &[u16]) -> Option<u16> {
        let (k, _) = self.input.key.filter(|(k, _)| focused && keys.contains(k))?;
        (self.input.key, self.keyboard, self.again) = (None, true, true);
        Some(k)
    }

    /// Up or left -1, down or right 1.
    pub fn arrow(&mut self, focused: bool) -> Option<i32> {
        let k = self.key(focused, &[VK_LEFT.0, VK_RIGHT.0, VK_UP.0, VK_DOWN.0])?;
        Some(if k == VK_LEFT.0 || k == VK_UP.0 { -1 } else { 1 })
    }

    /// The same with both directions.
    pub fn arrows(&mut self, focused: bool) -> Option<(i32, i32)> {
        let k = self.key(focused, &[VK_LEFT.0, VK_RIGHT.0, VK_UP.0, VK_DOWN.0])?;
        Some(((k == VK_RIGHT.0) as i32 - (k == VK_LEFT.0) as i32, (k == VK_DOWN.0) as i32 - (k == VK_UP.0) as i32))
    }

    pub fn mouse(&self) -> Option<(f32, f32)> {
        self.input.mouse
    }

    /// Where in the control it was grabbed.
    pub fn grab(&self) -> (f32, f32) {
        self.grab
    }

    pub fn pressed(&self) -> bool {
        self.input.pressed
    }

    /// Makes the area one that can be pressed.
    pub fn touch(&mut self, id: Id, a: Area, tab_stop: bool) -> Touch {
        let inside = |r: Area, (x, y): (f32, f32)| x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3];
        let on = self.input.mouse.is_some_and(|m| inside(a, m) && self.clip.is_none_or(|c| inside(c, m)));
        let over = on && self.active.is_none_or(|h| h == id);
        if on && self.input.pressed && self.active.is_none() {
            (self.active, self.keyboard) = (Some(id), false);
            self.focus = tab_stop.then_some(id);
            self.grab = self.input.mouse.map_or((0.0, 0.0), |m| (m.0 - a[0], m.1 - a[1]));
        }
        let dragged = self.active == Some(id);
        let mut clicked = dragged && self.input.released && over;
        if tab_stop {
            self.order.push((id, a, self.clip.is_some()));
        }
        let focused = self.focus == Some(id);
        clicked |= tab_stop && self.key(focused, &[VK_SPACE.0, VK_RETURN.0]).is_some();
        self.again |= clicked;
        Touch { over, held: dragged && over, dragged, clicked, focused }
    }

    // Drawing.

    fn ink(&self, c: Color, opacity: f32) -> &ID2D1SolidColorBrush {
        let part = |v: u8| v as f32 / 255.0;
        // SAFETY: a live brush; the colour is copied.
        unsafe { self.brush.SetColor(&D2D1_COLOR_F { r: part(c.r), g: part(c.g), b: part(c.b), a: part(c.a) * opacity }) };
        &self.brush
    }

    pub fn fill(&self, a: Area, radius: f32, c: Color, opacity: f32) {
        let r = D2D1_ROUNDED_RECT { rect: rect(a), radiusX: radius, radiusY: radius };
        // SAFETY: between BeginDraw and EndDraw, as everything that draws here.
        unsafe { self.gpu.d2d.FillRoundedRectangle(&r, self.ink(c, opacity)) };
    }

    pub fn outline(&self, a: Area, radius: f32, width: f32, c: Color, opacity: f32) {
        let r = D2D1_ROUNDED_RECT { rect: rect(a), radiusX: radius, radiusY: radius };
        // SAFETY: as in `fill`.
        unsafe { self.gpu.d2d.DrawRoundedRectangle(&r, self.ink(c, opacity), width, None) };
    }

    pub fn dot(&self, x: f32, y: f32, radius: f32, c: Color, opacity: f32) {
        // SAFETY: as in `fill`.
        unsafe { self.gpu.d2d.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x, Y: y }, radiusX: radius, radiusY: radius }, self.ink(c, opacity)) };
    }

    pub fn ring(&self, focused: bool, a: Area, radius: f32) {
        if focused && self.keyboard {
            self.outline([a[0] - 3.0, a[1] - 3.0, a[2] + 6.0, a[3] + 6.0], radius + 3.0, 2.0, self.colors.text, 1.0);
        }
    }

    pub fn clipped(&mut self, a: Area, f: impl FnOnce(&mut Ui)) {
        let before = self.clip.replace(a);
        // SAFETY: as in `fill`; the clip is taken back below.
        unsafe { self.gpu.d2d.PushAxisAlignedClip(&rect(a), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
        f(self);
        // SAFETY: the clip pushed above.
        unsafe { self.gpu.d2d.PopAxisAlignedClip() };
        self.clip = before;
    }

    fn line(&mut self, text: &str, t: Type, width: f32) -> Option<Rc<Line>> {
        let key = id((text, t, width.to_bits()));
        if let Some(l) = self.lines.get(&key) {
            return Some(l.clone());
        }
        let made = self.make_line(text, t, width).inspect_err(|e| log::warn!("a text cannot be set: {e}")).ok().map(Rc::new)?;
        self.lines.insert(key, made.clone());
        Some(made)
    }

    fn make_line(&mut self, text: &str, t: Type, width: f32) -> Result<Line> {
        if !self.formats.contains_key(&t) {
            let scale = if t.glyph { 1.0 } else { self.text_scale };
            let font = if t.glyph { self.signs } else { &self.font };
            let f = text_format(&self.gpu, font, DWRITE_FONT_WEIGHT(t.weight), t.size as f32 / 10.0 * scale, t.centered)?;
            // SAFETY: a live format of ours.
            unsafe {
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
                if t.wrap {
                    f.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
                }
            }
            self.formats.insert(t, f);
        }
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut m = DWRITE_TEXT_METRICS::default();
        // SAFETY: the text outlives the call that copies it.
        let layout = unsafe {
            let l = self.gpu.dwrite.CreateTextLayout(&units, &self.formats[&t], width.max(1.0), 10_000.0)?;
            l.GetMetrics(&mut m)?;
            l
        };
        Ok(Line { layout, size: [m.widthIncludingTrailingWhitespace, m.height] })
    }

    pub fn measure(&mut self, text: &str, t: Type, width: f32) -> [f32; 2] {
        self.line(text, t, width).map_or([0.0; 2], |l| l.size)
    }

    /// Draws from the top left corner of the area and gives the height it took.
    pub fn text(&mut self, text: &str, t: Type, x: f32, y: f32, width: f32, c: Color) -> f32 {
        let Some(l) = self.line(text, t, width) else { return 0.0 };
        // SAFETY: as in `fill`.
        unsafe { self.gpu.d2d.DrawTextLayout(Vector2 { X: x, Y: y }, &l.layout, self.ink(c, 1.0), D2D1_DRAW_TEXT_OPTIONS_CLIP) };
        l.size[1]
    }

    /// One line in the middle of the area's height.
    pub fn label(&mut self, text: &str, t: Type, a: Area, c: Color) {
        let h = self.measure(text, t, a[2])[1];
        self.text(text, t, a[0], a[1] + (a[3] - h) / 2.0, a[2], c);
    }

    // The page's parts, from top to bottom.

    /// What `f` puts down can be scrolled inside of `view`.
    pub fn scrolling(&mut self, view: Area, f: impl FnOnce(&mut Ui)) {
        self.scrolled = Some(view);
        let key = if self.active.is_none() { self.input.key.map(|k| k.0) } else { None };
        let page = view[3] - 60.0;
        self.scroll.target += self.input.wheel
            + match key {
                Some(k) if k == VK_NEXT.0 => page,
                Some(k) if k == VK_PRIOR.0 => -page,
                Some(k) if k == VK_HOME.0 => -1e6,
                Some(k) if k == VK_END.0 => 1e6,
                _ => 0.0,
            };
        // Whole pixels: the text does not shiver.
        let top = view[1] - self.scroll.value.round();
        (self.x, self.y, self.w) = (view[0] + 24.0, top + 4.0, view[2] - 48.0);
        self.clipped(view, |ui| f(ui));
        let (height, thumb) = (self.y - top + 4.0, id("scroll"));
        let most = (height - view[3]).max(0.0);
        let target = self.scroll.target.clamp(0.0, most);
        if target != self.scroll.target {
            self.scroll.target = target;
        }
        if !self.scroll.at_rest() {
            self.moving = true;
        }
        if most > 0.0 {
            let long = (view[3] * view[3] / height).max(36.0);
            let way = view[3] - long - 8.0;
            let bar = [view[0] + view[2] - 14.0, view[1] + 4.0 + self.scroll.value.clamp(0.0, most) / most * way, 12.0, long];
            let t = self.touch(thumb, bar, false);
            if let (true, Some(m)) = (t.dragged, self.input.mouse) {
                let to = ((m.1 - self.grab.1 - view[1] - 4.0) / way).clamp(0.0, 1.0) * most;
                (self.scroll.value, self.scroll.target, self.scroll.speed) = (to, to, 0.0);
                self.moving = true;
            }
            let wide = self.anim(id("scroll wide"), (t.over || t.dragged) as u8 as f32, 0.2);
            let w = 4.0 + 3.0 * wide;
            self.fill([bar[0] + 10.0 - w, bar[1], w, bar[3]], w / 2.0, self.colors.text, 0.22 + 0.2 * wide);
        }
    }

    /// Another page begins at its top.
    pub fn rewind(&mut self) {
        self.scroll = Spring::new(0.0, self.scroll.response);
    }

    /// A rounded card around some rows.
    pub fn group(&mut self, title: &str, f: impl FnOnce(&mut Ui)) {
        if !title.is_empty() {
            let h = self.text(title, HEAD, self.x + 4.0, self.y, self.w - 8.0, self.colors.text);
            self.y += h + 8.0;
        }
        let (key, top) = (id((title, self.order.len(), "group")), self.y);
        let known = self.heights.get(&key).copied().unwrap_or(0.0);
        let a = [self.x, top, self.w, known];
        self.fill(a, 14.0, self.colors.card, 1.0);
        self.first = true;
        f(self);
        let height = self.y - top;
        if (height - known).abs() > 0.5 {
            self.heights.insert(key, height);
            self.again = true;
        }
        self.y += 22.0;
    }

    fn divide(&mut self) {
        if !self.first {
            self.fill([self.x + PAD, self.y, self.w - 2.0 * PAD, 1.0], 0.0, self.colors.line, 1.0);
        }
        self.first = false;
    }

    /// A title with its explanation at the left; gives the room for a control of this size at the right.
    pub fn row(&mut self, title: &str, about: &str, control: [f32; 2]) -> Area {
        self.divide();
        let mark = self.mark.take();
        let left = PAD + if mark.is_some() { 46.0 } else { 0.0 };
        let width = self.w - PAD - left - if control[0] > 0.0 { control[0] + 20.0 } else { 0.0 };
        let (t, d) = (if title.is_empty() { 0.0 } else { self.measure(title, STRONG.wrapped(), width)[1] }, if about.is_empty() { 0.0 } else { self.measure(about, SMALL.wrapped(), width)[1] + 2.0 });
        let height = (t + d + 26.0).max(control[1] + 24.0);
        let y = self.y + (height - t - d) / 2.0;
        if let Some((glyph, color)) = mark {
            self.badge(glyph, color, [self.x + PAD, self.y + (height - 32.0) / 2.0, 32.0, 32.0]);
        }
        self.text(title, STRONG.wrapped(), self.x + left, y, width, self.colors.text);
        if d > 0.0 {
            self.text(about, SMALL.wrapped(), self.x + left, y + t + 2.0, width, self.colors.soft);
        }
        let a = [self.x + self.w - PAD - control[0], self.y + (height - control[1]) / 2.0, control[0], control[1]];
        self.y += height;
        a
    }

    /// The next row gets a badge.
    pub fn mark(&mut self, glyph: &'static str, color: u32) {
        self.mark = Some((glyph, color));
    }

    /// Room under the last row, over the card's whole width.
    pub fn block(&mut self, height: f32) -> Area {
        let a = [self.x + PAD, self.y, self.w - 2.0 * PAD, height];
        self.y += height + 16.0;
        self.first = false;
        a
    }

    /// Many short texts below each other, without lines between them.
    pub fn entries<'a>(&mut self, all: impl Iterator<Item = (&'a str, Color)>) {
        self.divide();
        self.y += 12.0;
        for (text, c) in all {
            self.y += self.text(text, SMALL.wrapped(), self.x + PAD, self.y, self.w - 2.0 * PAD, c) + 6.0;
        }
        self.y += 8.0;
    }

    pub fn paragraph(&mut self, text: &str) {
        let h = self.text(text, SMALL.wrapped(), self.x + 4.0, self.y, self.w - 8.0, self.colors.soft);
        self.y += h + 18.0;
    }

    /// True when it was switched.
    pub fn toggle(&mut self, key: &str, title: &str, about: &str, on: bool) -> bool {
        let a = self.row(title, about, [46.0, 26.0]);
        self.switch(id((key, "toggle")), a, on)
    }

    /// The switch alone, 46 by 26. True when it was switched.
    pub fn switch(&mut self, id_: Id, a: Area, on: bool) -> bool {
        let t = self.touch(id_, a, true);
        let (at, press) = (self.anim(id((id_, 0)), on as u8 as f32, 0.28), self.anim(id((id_, 1)), t.held as u8 as f32, 0.18));
        let c = self.colors;
        self.fill(a, 13.0, between(Color { a: 70, ..c.soft }, c.accent, at), 1.0);
        // The knob stretches under the finger, towards where it will go.
        let w = 20.0 + 4.0 * press;
        self.fill([a[0] + 3.0 + at * (40.0 - w), a[1] + 3.0, w, 20.0], 10.0, between(Color { r: 255, g: 255, b: 255, a: 255 }, c.on_accent, at), 1.0);
        self.ring(t.focused, a, 13.0);
        t.clicked
    }

    /// The new value, 0 to 1, while it is being moved.
    pub fn slider(&mut self, key: &str, a: Area, value: f32, step: f32) -> Option<f32> {
        let id_ = id((key, "slider"));
        let t = self.touch(id_, [a[0], a[1], a[2], a[3]], true);
        let (left, room, cy) = (a[0] + 10.0, a[2] - 20.0, a[1] + a[3] / 2.0);
        let mut new = None;
        if let (true, Some((x, _))) = (t.dragged, self.input.mouse) {
            // Grabbed at the knob it keeps its distance to the hand; beside it, it jumps there.
            let slip_id = id((id_, "slip"));
            if self.input.pressed {
                let slip = x - (left + value * room);
                let slip = if slip.abs() < 12.0 { slip } else { 0.0 };
                self.springs.insert(slip_id, Spring::new(slip, 0.1));
            }
            let slip = self.springs.get(&slip_id).map_or(0.0, |s| s.value);
            new = Some(((x - slip - left) / room).clamp(0.0, 1.0));
        } else if let Some(way) = self.arrow(t.focused) {
            new = Some((value + way as f32 * step).clamp(0.0, 1.0));
        }
        let shown = new.unwrap_or(value);
        let size = self.anim(id((id_, 1)), if t.dragged { 1.0 } else if t.over { 0.5 } else { 0.0 }, 0.2);
        let c = self.colors;
        self.fill([left, cy - 2.0, room, 4.0], 2.0, c.text, 0.18);
        self.fill([left, cy - 2.0, room * shown, 4.0], 2.0, c.accent, 1.0);
        self.dot(left + room * shown, cy, 10.5, Color { r: 0, g: 0, b: 0, a: 40 }, 1.0);
        self.dot(left + room * shown, cy, 9.5, Color { r: 255, g: 255, b: 255, a: 255 }, 1.0);
        self.dot(left + room * shown, cy, 4.5 + 1.8 * size, c.accent, 1.0);
        self.ring(t.focused, a, 8.0);
        new.filter(|n| *n != value)
    }

    fn button_look(&mut self, id_: Id, t: Touch, a: Area, main: bool) -> Color {
        let (over, press) = (self.anim(id((id_, 0)), t.over as u8 as f32, 0.18), self.anim(id((id_, 1)), t.held as u8 as f32, 0.12));
        let c = self.colors;
        let a = [a[0] + press * 1.5, a[1] + press, a[2] - press * 3.0, a[3] - press * 2.0];
        if main {
            self.fill(a, a[3] / 2.0, c.accent, 1.0 - 0.12 * over - 0.12 * press);
        } else {
            self.fill(a, a[3] / 2.0, c.control, 1.0 + 0.6 * over + 0.6 * press);
        }
        self.ring(t.focused, a, a[3] / 2.0);
        if main { c.on_accent } else { c.text }
    }

    pub fn button_size(&mut self, text: &str) -> [f32; 2] {
        [self.measure(text, STRONG, 600.0)[0].ceil() + 34.0, 34.0 * self.text_scale.max(1.0)]
    }

    /// The id of a button, to give it the focus.
    pub fn button_id(&self, key: &str) -> Id {
        id((key, "button"))
    }

    /// The program's own icon, large.
    pub fn logo(&mut self, a: Area, opacity: f32) {
        const SIZE: u32 = 232;
        if self.logo.is_none() {
            let props = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0, ..Default::default() };
            let pixels = crate::logo::pixels(SIZE as usize);
            // SAFETY: as many bytes as the size and the length of a line say; they are copied.
            let made = unsafe { self.gpu.d2d.CreateBitmap(D2D_SIZE_U { width: SIZE, height: SIZE }, Some(pixels.as_ptr().cast()), SIZE * 4, &props) };
            self.logo = made.inspect_err(|e| log::warn!("the logo cannot be drawn: {e}")).ok();
        }
        if let Some(b) = &self.logo {
            // SAFETY: between BeginDraw and EndDraw, a bitmap of this context.
            unsafe { self.gpu.d2d.DrawBitmap(b, Some(&rect(a)), opacity, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None, None) };
        }
    }

    pub fn button(&mut self, key: &str, text: &str, a: Area, main: bool) -> bool {
        let id_ = self.button_id(key);
        let t = self.touch(id_, a, true);
        let c = self.button_look(id_, t, a, main);
        self.label(text, STRONG.centered(), a, c);
        t.clicked
    }

    /// Choices of which one holds. They are one stop of the Tab key; the arrows go from one to the next.
    pub fn chips(&mut self, key: &str, names: &[&str], chosen: Option<usize>) -> Option<usize> {
        let (h, gap) = (32.0 * self.text_scale.max(1.0), 8.0);
        let (left, right) = (self.x + PAD, self.x + self.w - PAD);
        let (mut x, mut y, mut places) = (left, self.y, vec![]);
        for n in names {
            let w = (self.measure(n, BODY, 600.0)[0].ceil() + 28.0).min(right - left);
            if x + w > right + 0.5 {
                (x, y) = (left, y + h + gap);
            }
            places.push([x, y, w, h]);
            x += w + gap;
        }
        self.block(y + h - self.y);
        self.choices(key, &places, chosen, |ui, i, a, on, t| {
            let c = ui.colors;
            let press = ui.anim(id((key, i, "press")), t.held as u8 as f32, 0.12);
            let a = [a[0] + press * 1.5, a[1] + press, a[2] - press * 3.0, a[3] - press * 2.0];
            ui.fill(a, h / 2.0, c.control, (1.0 + 0.6 * t.over as u8 as f32) * (1.0 - on));
            ui.fill(a, h / 2.0, c.accent, on);
            ui.label(names[i], BODY.centered(), a, between(c.text, c.on_accent, on));
        })
    }

    /// Choices with a picture each, in columns.
    pub fn tiles(&mut self, key: &str, count: usize, columns: usize, height: f32, chosen: Option<usize>, mut draw: impl FnMut(&mut Ui, usize, Area)) -> Option<usize> {
        let gap = 10.0;
        // No wider than its picture needs.
        let w = ((self.w - 2.0 * PAD - gap * (columns - 1) as f32) / columns as f32).min(WIDEST_TILE);
        let rows = count.div_ceil(columns);
        let a = self.block(rows as f32 * (height + gap) - gap);
        let places: Vec<Area> = (0..count).map(|i| [a[0] + (i % columns) as f32 * (w + gap), a[1] + (i / columns) as f32 * (height + gap), w, height]).collect();
        self.choices(key, &places, chosen, |ui, i, a, on, t| {
            let c = ui.colors;
            let press = ui.anim(id((key, i, "press")), t.held as u8 as f32, 0.12);
            let a = [a[0] + press * 2.0, a[1] + press * 2.0, a[2] - press * 4.0, a[3] - press * 4.0];
            ui.fill(a, 12.0, c.control, 0.7 + 0.6 * t.over as u8 as f32);
            draw(ui, i, a);
            ui.outline([a[0] + 1.0, a[1] + 1.0, a[2] - 2.0, a[3] - 2.0], 11.0, 2.0, c.accent, on);
        })
    }

    /// Choices that need some words each: one below the other, as wide as the card, with everything to compare in sight. `draw` explains one
    /// of them with a picture, `high` high.
    pub fn ways(&mut self, key: &str, ways: &[(&str, &str)], chosen: Option<usize>, high: f32, mut draw: impl FnMut(&mut Ui, usize, Area)) -> Option<usize> {
        const LEFT: f32 = 46.0;
        let w = self.w - 2.0 * PAD;
        let head = self.measure("X", STRONG, w)[1];
        let (mut y, mut places) = (self.y, vec![]);
        for (_, about) in ways {
            let h = head + self.measure(about, SMALL.wrapped(), w - LEFT - 14.0)[1] + 34.0 + high;
            places.push([self.x + PAD, y, w, h]);
            y += h + 10.0;
        }
        self.block(y - 10.0 - self.y);
        self.choices(key, &places, chosen, |ui, i, a, on, t| {
            let c = ui.colors;
            ui.fill(a, 12.0, c.control, 0.7 + 0.6 * t.over as u8 as f32);
            ui.outline([a[0] + 1.0, a[1] + 1.0, a[2] - 2.0, a[3] - 2.0], 11.0, 2.0, c.accent, on);
            let mark = [a[0] + 15.0, a[1] + 12.0 + head / 2.0 - 9.0, 18.0, 18.0];
            ui.outline(mark, 9.0, 1.5, c.soft, 1.0 - on);
            ui.fill(mark, 9.0, c.accent, on);
            ui.fill([mark[0] + 5.0, mark[1] + 5.0, 8.0, 8.0], 4.0, c.on_accent, on);
            ui.text(ways[i].0, STRONG, a[0] + LEFT, a[1] + 11.0, w - LEFT, c.text);
            ui.text(ways[i].1, SMALL.wrapped(), a[0] + LEFT, a[1] + 13.0 + head, w - LEFT - 14.0, c.soft);
            draw(ui, i, [a[0] + LEFT, a[1] + a[3] - high - 12.0, a[2] - LEFT - 14.0, high]);
        })
    }

    fn choices(&mut self, key: &str, places: &[Area], chosen: Option<usize>, mut draw: impl FnMut(&mut Ui, usize, Area, f32, Touch)) -> Option<usize> {
        let whole = id((key, "choices"));
        let (mut new, mut focused) = (None, self.focus == Some(whole));
        for (i, a) in places.iter().enumerate() {
            let one = id((whole, i));
            let t = self.touch(one, *a, false);
            if t.dragged && self.input.pressed {
                (self.focus, focused) = (Some(whole), true);
            }
            if t.clicked {
                new = Some(i);
            }
            let on = self.anim(id((one, "on")), (chosen == Some(i)) as u8 as f32, 0.2).clamp(0.0, 1.0);
            draw(self, i, *a, on, t);
        }
        let at = chosen.unwrap_or(0).min(places.len().saturating_sub(1));
        if let Some(a) = places.get(at) {
            self.order.push((whole, *a, self.clip.is_some()));
            self.ring(focused, *a, 14.0);
            if self.key(focused, &[VK_SPACE.0, VK_RETURN.0]).is_some() {
                new = Some(at);
            } else if let Some(way) = self.arrow(focused) {
                new = Some(if chosen.is_none() { at } else { (at as i32 + way).rem_euclid(places.len() as i32) as usize });
            }
        }
        new
    }
}

pub fn rect(a: Area) -> D2D_RECT_F {
    D2D_RECT_F { left: a[0], top: a[1], right: a[0] + a[2], bottom: a[1] + a[3] }
}

/// The area in the window's pixels.
pub fn pixels(a: Area, scale: f32) -> RECT {
    let px = |v: f32| (v * scale).round() as i32;
    RECT { left: px(a[0]), top: px(a[1]), right: px(a[0] + a[2]), bottom: px(a[1] + a[3]) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_on_the_accent_can_always_be_read() {
        let c = |v: u32| Color { r: (v >> 16) as u8, g: (v >> 8) as u8, b: v as u8, a: 255 };
        // Black on a pale accent and white on a deep one, whatever the file says.
        assert_eq!(readable_on(c(0x4cc2ff), c(0x000000)), c(0x000000));
        assert_eq!(readable_on(c(0x0a2a6b), c(0x000000)), c(0xffffff));
        assert_eq!(readable_on(c(0xffe27a), c(0xffffff)).r, 0);
    }

    #[test]
    fn grounds_are_opaque_in_every_theme() {
        for theme in ["light", "dark", "black"] {
            let c = Colors::of(&Look::of_windows(Some(theme)));
            assert!(c.ground.a == 255 && c.card.a == 255 && c.side.a == 255, "{theme}");
        }
    }

    fn ui() -> Ui {
        let look = Look::of_windows(Some("dark"));
        Ui::new(Gpu::new().unwrap(), &look, true).unwrap()
    }

    #[test]
    fn a_press_counts_only_when_it_ends_where_it_began() {
        let mut u = ui();
        let a = [10.0, 10.0, 50.0, 20.0];
        let run = |u: &mut Ui, e: Event| {
            u.take(e);
            u.begin(0.0);
            let t = u.touch(1, a, true);
            u.end();
            t
        };
        assert!(run(&mut u, Event::Down(20.0, 15.0)).held);
        assert!(run(&mut u, Event::Up(20.0, 15.0)).clicked);
        run(&mut u, Event::Down(20.0, 15.0));
        assert!(!run(&mut u, Event::Move(200.0, 15.0)).held);
        assert!(!run(&mut u, Event::Up(200.0, 15.0)).clicked);
        assert!(!run(&mut u, Event::Move(20.0, 15.0)).clicked);
    }

    #[test]
    fn the_keyboard_reaches_every_control() {
        let mut u = ui();
        let run = |u: &mut Ui, key| {
            u.take(Event::Key(key, false));
            u.begin(0.0);
            let hit = [1, 2, 3].map(|i| u.touch(i, [0.0, i as f32 * 30.0, 50.0, 20.0], true).clicked);
            u.end();
            hit
        };
        run(&mut u, VK_TAB.0);
        assert!(u.focus == Some(1) && u.keyboard);
        run(&mut u, VK_TAB.0);
        assert_eq!(run(&mut u, VK_SPACE.0), [false, true, false]);
        run(&mut u, VK_TAB.0);
        run(&mut u, VK_TAB.0);
        assert_eq!(u.focus, Some(1), "it goes round");
    }
}
