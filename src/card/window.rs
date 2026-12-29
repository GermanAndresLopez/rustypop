//! The window a card is shown in: borderless, on top, never in focus, and transparent around the card.

use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, WPARAM};
use rf_glass::{GlassEffects, GlassOptions, GlassState, LookParams};
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Graphics::DirectComposition::{DCompositionCreateDevice, IDCompositionDevice, IDCompositionEffectGroup, IDCompositionTarget, IDCompositionVisual};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET, DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIFactory2, IDXGISwapChain1,
};
use windows::Win32::Graphics::Gdi::{
    DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW, GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MONITORINFOEXW, MonitorFromPoint,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Error, PCWSTR, Result, w};
use windows_numerics::Matrix3x2;

use super::anim::{FINAL, Spring, model_time, unit};
use super::gpu::{self, Gpu};
use super::input::{self, Event};
use super::models::Kind;
use super::painter::{Card, Painter};
use super::place::{self, Rect};
use super::scene::Shot;
use super::{Content, Layout, MARGIN, Skin};
use crate::config::{FrameRate, ModelStyle, MonitorChoice, Settings, Tone};
use crate::look::Look;

const CLASS: PCWSTR = w!("RustyPop.Card");
/// Logical pixels the card travels when it comes and goes.
const TRAVEL: f32 = 90.0;

/// A card that has to make room for the next one stays this long in all.
const READABLE: Duration = Duration::from_millis(1200);

/// Radians the device turns for each logical pixel of a drag.
const TURN: f32 = 0.0105;
/// Logical pixels: a mouse that moved less than this has clicked.
const CLICK: f32 = 5.0;

/// What there is to do next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    /// Draw again at once: the drawing itself waits for the screen.
    Draw,
    /// Nothing moves until then. `None`: until something happens.
    Sleep(Option<Instant>),
    /// The card is gone.
    Gone,
}

/// How a card came to its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Ending {
    /// Its time was over, or the user sent it away.
    Gone,
    /// The user clicked on it.
    Clicked,
    /// The program shall end.
    Quit,
    /// The user put it at this place (as `Settings::own_position`).
    Placed([u32; 2]),
}

/// What a card is told while it is on the screen.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum News {
    Say(Content),
    /// Another one waits for its place.
    Leave,
}

/// A card to be shown.
pub struct Showing<'a> {
    pub kind: Kind,
    pub model_style: ModelStyle,
    pub tone: Option<Tone>,
    pub content: &'a Content,
    /// Something new, if there is.
    pub update: &'a dyn Fn() -> Option<News>,
    pub settings: &'a Settings,
    pub look: &'a Look,
    /// Dragging moves the card, to choose its place.
    pub placing: bool,
}

/// A window, taken down with its owner.
pub struct Window(pub HWND);

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: our own window, made and dropped on the same thread.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dragging {
    /// Turns the device.
    Turn,
    /// Pushes the card out of the screen, or back.
    Push,
    /// Moves the card to a new place.
    Place,
    Close,
}

struct Drag {
    what: Dragging,
    from: (i32, i32),
    /// What was dragged stood here when it began.
    start: (f32, f32),
    moved: bool,
    /// Where the mouse was lately, for its speed.
    trail: Vec<(Instant, i32, i32)>,
}

impl Drag {
    /// Pixels a second at the end of the drag.
    fn speed(&self, now: Instant) -> (f32, f32) {
        let recent: Vec<_> = self.trail.iter().filter(|p| now - p.0 < Duration::from_millis(100)).collect();
        match (recent.first(), recent.last()) {
            (Some(a), Some(b)) if b.0 > a.0 => {
                let dt = (b.0 - a.0).as_secs_f32().max(0.008);
                ((b.1 - a.1) as f32 / dt, (b.2 - a.2) as f32 / dt)
            }
            _ => (0.0, 0.0),
        }
    }
}

struct CardWindow {
    painter: Painter,
    swap_chain: IDXGISwapChain1,
    composition: IDCompositionDevice,
    visual: IDCompositionVisual,
    fade: IDCompositionEffectGroup,
    _target: IDCompositionTarget,
    gpu: Gpu,
    scale: f32,
    /// 1: comes from below, -1: from above.
    from: f32,
    /// Screen refreshes for each frame.
    interval: u32,
    /// Windows' animations are off.
    still: bool,
    here: Spring,
    /// The close button, 0 to 1, and how much of it is drawn.
    close: Spring,
    close_drawn: f32,
    /// The level's bar, 0 to 1: it grows when the level becomes known later.
    grown: Spring,
    grown_drawn: f32,
    turn: Spring,
    push: Spring,
    clock: f32,
    last: Instant,
    leave_at: Option<Instant>,
    hover: bool,
    drag: Option<Drag>,
    ending: Ending,
    /// The card on the screen, and the monitor it is on.
    card: Rect,
    monitor: Monitor,
    layout: Layout,
    placing: bool,
    glass: Option<GlassOptions>,
    // Last: the windows go after everything that draws into them.
    input: Window,
    window: Window,
}

impl Drop for CardWindow {
    fn drop(&mut self) {
        if self.glass.is_some() {
            rf_glass::detach(self.window.0.0 as isize);
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Monitor {
    work: Rect,
    scale: f32,
    refresh: u32,
}

fn monitor(choice: MonitorChoice) -> Result<Monitor> {
    let mut at = POINT::default();
    // SAFETY: plain questions; every structure says its own size and outlives its call.
    unsafe {
        if choice == MonitorChoice::Cursor {
            let _ = GetCursorPos(&mut at);
        }
        let m: HMONITOR = MonitorFromPoint(at, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFOEXW { monitorInfo: MONITORINFO { cbSize: size_of::<MONITORINFOEXW>() as u32, ..Default::default() }, ..Default::default() };
        GetMonitorInfoW(m, &mut info.monitorInfo).ok()?;
        let (mut dpi, mut same) = (96, 96);
        GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dpi, &mut same)?;
        let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
        let known = EnumDisplaySettingsW(PCWSTR(info.szDevice.as_ptr()), ENUM_CURRENT_SETTINGS, &mut mode).as_bool();
        let r = info.monitorInfo.rcWork;
        Ok(Monitor {
            work: Rect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top },
            scale: dpi as f32 / 96.0,
            refresh: if known && mode.dmDisplayFrequency > 1 { mode.dmDisplayFrequency } else { 60 },
        })
    }
}

/// How many refreshes each frame stays, so that no more than about `frames` are drawn in a second.
fn refreshes(refresh: u32, frames: u32) -> u32 {
    ((refresh as f32 / frames as f32).round() as u32).clamp(1, 4)
}

fn on_battery() -> bool {
    let mut s = SYSTEM_POWER_STATUS::default();
    // SAFETY: the structure outlives the call.
    unsafe { GetSystemPowerStatus(&mut s) }.is_ok() && s.ACLineStatus == 0
}

pub fn animations_off() -> bool {
    let mut on = windows::core::BOOL(1);
    // SAFETY: this question writes one BOOL.
    let asked = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    asked.is_ok() && !on.as_bool()
}

/// Monitors came, went or changed since a card last asked.
static SCREENS: AtomicBool = AtomicBool::new(false);

extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_DISPLAYCHANGE || msg == WM_DPICHANGED || msg == WM_SETTINGCHANGE && wp.0 as u32 == SPI_SETWORKAREA.0 {
        SCREENS.store(true, Ordering::Relaxed);
        if msg == WM_DPICHANGED {
            // The card is made again in its new size; Windows need not stretch it.
            return LRESULT(0);
        }
    }
    // SAFETY: the arguments are the ones we were called with.
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

fn make_window(r: Rect) -> Result<Window> {
    // SAFETY: constant names and a procedure that lives as long as the program. Registering the class again fails and does no harm.
    unsafe {
        let module = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: module, lpszClassName: CLASS, ..Default::default() });
        // Layered and transparent: clicks beside the card go to what is under it.
        let ex = WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TRANSPARENT;
        let window = Window(CreateWindowExW(ex, CLASS, w!("RustyPop"), WS_POPUP, r.x, r.y, r.w, r.h, None, None, Some(module), None)?);
        // Until a layered window has its opacity Windows does not let the glass leave it out of its picture of the screen.
        SetLayeredWindowAttributes(window.0, COLORREF(0), 255, LWA_ALPHA)?;
        Ok(window)
    }
}

impl CardWindow {
    fn new(s: &Showing, content: &Content) -> Result<CardWindow> {
        let (settings, look) = (s.settings, s.look);
        let monitor = monitor(settings.monitor)?;
        let scale = monitor.scale * settings.card_scale as f32 / 100.0;
        let layout = Layout::new(settings.card_size, content.level.is_some(), look.text_percent as f32 / 100.0);
        let card = place::card(monitor.work, layout.size, scale, settings.position, settings.own_position);
        let skin = Skin::new(settings.card_style, look);
        let shown = Card { kind: s.kind, model_style: s.model_style, tone: s.tone, content, layout, skin, font: &look.font, scale };
        let size = shown.window_size();
        let px = |v: f32| (v * scale).round() as i32;
        let window = make_window(Rect { x: card.x - px(MARGIN[0]), y: card.y - px(MARGIN[1]), w: size[0] as i32, h: size[1] as i32 })?;

        let gpu = Gpu::new()?;
        let mut painter = Painter::new(&gpu, &shown)?;
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: size[0],
            Height: size[1],
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            ..Default::default()
        };
        // SAFETY: creation calls on live devices for a window of ours; the returned interfaces own what they give.
        let (swap_chain, composition, target, visual, fade) = unsafe {
            let factory: IDXGIFactory2 = gpu.dxgi.GetAdapter()?.GetParent()?;
            let swap_chain = factory.CreateSwapChainForComposition(&gpu.device, &desc, None)?;
            let composition: IDCompositionDevice = DCompositionCreateDevice(&gpu.dxgi)?;
            let target = composition.CreateTargetForHwnd(window.0, true)?;
            let (visual, fade) = (composition.CreateVisual()?, composition.CreateEffectGroup()?);
            visual.SetContent(&swap_chain)?;
            visual.SetEffect(&fade)?;
            target.SetRoot(&visual)?;
            (swap_chain, composition, target, visual, fade)
        };

        // The glass is a second layer of the same window, under ours.
        let mut glass = None;
        if painter.has_glass() {
            let g = look.glass;
            rf_glass::set_look(LookParams { frost: g.frost, tint: g.tint, refraction: g.refraction, saturation: g.saturation });
            let options = GlassOptions { radius_px: Some(layout.radius * scale), cut_corners: true, shape: Some([0.0; 4]), ..GlassOptions::window(skin.dark) };
            if rf_glass::attach_with(window.0.0 as isize, options) {
                glass = Some(options);
            } else {
                log::warn!("there is no glass here; the card has its own background");
                painter.without_glass(&gpu)?;
            }
        }

        let frames = match settings.frame_rate {
            FrameRate::Sixty => 60,
            FrameRate::Thirty => 30,
            FrameRate::Auto => if on_battery() { 30 } else { 60 },
        };
        let mut here = Spring::new(0.0, 0.42);
        here.target = 1.0;
        let now = Instant::now();
        let mut out = CardWindow {
            painter,
            swap_chain,
            composition,
            visual,
            fade,
            _target: target,
            gpu,
            scale,
            from: if place::from_top(settings.position, settings.own_position) { -1.0 } else { 1.0 },
            interval: refreshes(monitor.refresh, frames),
            still: animations_off(),
            here,
            close: Spring::new(0.0, 0.2),
            close_drawn: 0.0,
            grown: Spring::new(1.0, 0.6),
            grown_drawn: 1.0,
            turn: Spring { damping: 0.75, ..Spring::new(0.0, 0.8) },
            push: Spring { damping: 0.86, ..Spring::new(0.0, 0.4) },
            clock: 0.0,
            last: now,
            leave_at: (settings.duration_seconds > 0 && !s.placing).then(|| now + Duration::from_secs(settings.duration_seconds.into())),
            hover: false,
            drag: None,
            ending: Ending::Gone,
            card,
            monitor,
            layout,
            placing: s.placing,
            glass,
            input: input::window(card, (layout.radius * scale) as i32)?,
            window,
        };
        // The first picture is there before the window is.
        out.draw(1)?;
        // SAFETY: our own windows; shown without taking the focus, the one for the mouse above the other.
        unsafe {
            let _ = ShowWindow(out.window.0, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(out.input.0, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        if out.glass.is_some() {
            rf_glass::shown(out.window.0.0 as isize);
        }
        Ok(out)
    }

    /// Goes on where a card was whose graphics device got lost.
    fn go_on_from(&mut self, clock: f32, here: Spring, leave_at: Option<Instant>) {
        (self.clock, self.here, self.leave_at) = (clock, here, leave_at);
    }

    /// Says something else. False: that needs a card of another size.
    fn say(&mut self, s: &Showing, content: &Content, had_level: bool) -> Result<bool> {
        let layout = Layout::new(s.settings.card_size, content.level.is_some(), s.look.text_percent as f32 / 100.0);
        if layout.size != self.layout.size {
            return Ok(false);
        }
        self.painter.say(&self.gpu, content, layout, &s.look.font)?;
        self.layout = layout;
        // Drawn with the next frame, whatever is on the card now.
        self.grown_drawn = -1.0;
        if content.level.is_some() && !had_level && !self.still {
            self.grown.value = 0.0;
        }
        Ok(true)
    }

    fn leave(&mut self) {
        self.leave_at = None;
        (self.here.target, self.here.response) = (0.0, 0.32);
    }

    /// Whether the point of the screen is in the area of the card.
    fn over(&self, area: super::Area, (x, y): (i32, i32)) -> bool {
        let (x, y) = ((x - self.card.x) as f32 / self.scale, (y - self.card.y) as f32 / self.scale);
        x >= area[0] && y >= area[1] && x < area[0] + area[2] && y < area[1] + area[3]
    }

    fn on_event(&mut self, event: Event, now: Instant) {
        if self.here.target == 0.0 {
            return;
        }
        match event {
            Event::Move(x, y) => {
                self.set_hover(true, now);
                let Some(mut d) = self.drag.take() else { return };
                let (dx, dy) = ((x - d.from.0) as f32, (y - d.from.1) as f32);
                d.moved |= dx.hypot(dy) > CLICK * self.scale;
                if d.trail.len() > 8 {
                    d.trail.remove(0);
                }
                d.trail.push((now, x, y));
                match d.what {
                    Dragging::Turn => self.turn = Spring { value: d.start.0 + dx / self.scale * TURN, speed: 0.0, ..self.turn },
                    Dragging::Push => {
                        let mut to = d.start.1 + dy;
                        if to * self.from < 0.0 {
                            // Towards the middle of the screen it gives way less and less.
                            let room = 120.0 * self.scale;
                            to = to * room * 0.55 / (room + 0.55 * to.abs());
                        }
                        self.push = Spring { value: to, target: to, speed: 0.0, ..self.push };
                    }
                    Dragging::Place => self.move_to((d.start.0 + dx) as i32, (d.start.1 + dy) as i32),
                    Dragging::Close => {}
                }
                self.turn.target = self.turn.value;
                self.drag = Some(d);
            }
            Event::Leave => self.set_hover(false, now),
            Event::Down(x, y) => {
                let what = match () {
                    _ if self.over(self.layout.close, (x, y)) => Dragging::Close,
                    _ if self.placing => Dragging::Place,
                    _ if self.over(self.layout.model, (x, y)) => Dragging::Turn,
                    _ => Dragging::Push,
                };
                let start = match what {
                    Dragging::Turn => (self.turn.value, 0.0),
                    Dragging::Place => (self.card.x as f32, self.card.y as f32),
                    Dragging::Push | Dragging::Close => (0.0, self.push.value),
                };
                self.drag = Some(Drag { what, from: (x, y), start, moved: false, trail: vec![(now, x, y)] });
            }
            Event::Up(x, y) => {
                let Some(d) = self.drag.take() else { return };
                let (vx, vy) = d.speed(now);
                match d.what {
                    Dragging::Close => {
                        if self.over(self.layout.close, (x, y)) {
                            self.leave();
                        }
                    }
                    Dragging::Place => {
                        if d.moved {
                            self.ending = Ending::Placed(place::own(self.monitor.work, self.card));
                            self.leave_at = Some(now + Duration::from_secs(3));
                        }
                    }
                    _ if !d.moved => {
                        self.ending = Ending::Clicked;
                        self.leave();
                    }
                    Dragging::Turn => {
                        // It spins on and comes to rest facing the user again.
                        self.turn.speed = vx / self.scale * TURN;
                        self.turn.target = ((self.turn.value + self.turn.speed * 0.25) / TAU).round() * TAU;
                    }
                    Dragging::Push => {
                        self.push.speed = vy;
                        // Where it would come to rest by itself decides.
                        if (self.push.value + vy * 0.1) * self.from > 60.0 * self.scale {
                            self.push.target = self.push.value + self.from * 60.0 * self.scale;
                            self.leave();
                        } else {
                            self.push.target = 0.0;
                        }
                    }
                }
            }
            Event::Lost => {
                if self.drag.take().is_some() {
                    (self.push.target, self.turn.target) = (0.0, (self.turn.value / TAU).round() * TAU);
                }
            }
        }
    }

    fn set_hover(&mut self, on: bool, now: Instant) {
        if self.hover != on {
            self.hover = on;
            self.close.target = on as u32 as f32;
            // Who has just looked at it gets a moment more.
            self.leave_at = self.leave_at.map(|t| t.max(now + Duration::from_millis(1200)));
        }
    }

    fn move_to(&mut self, x: i32, y: i32) {
        let (w, c) = (self.monitor.work, self.card);
        (self.card.x, self.card.y) = (x.min(w.x + w.w - c.w).max(w.x), y.min(w.y + w.h - c.h).max(w.y));
        let r = self.painter.card_rect();
        // SAFETY: our own windows; only their places change.
        unsafe {
            let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
            let _ = SetWindowPos(self.window.0, None, self.card.x - r.left, self.card.y - r.top, 0, 0, flags);
            let _ = SetWindowPos(self.input.0, None, self.card.x, self.card.y, 0, 0, flags);
        }
    }

    /// Moves everything on to now and draws it.
    fn step(&mut self) -> Result<Next> {
        let now = Instant::now();
        // A long pause is not made up for.
        let dt = (now - self.last).as_secs_f32().min(0.05);
        self.last = now;
        self.clock += dt;
        for event in input::take() {
            self.on_event(event, now);
        }
        let held = self.hover || self.drag.is_some();
        if !held && self.leave_at.is_some_and(|t| now >= t) {
            self.leave();
        }
        self.here.step(dt);
        self.close.step(dt);
        self.push.step(dt);
        self.grown.step(dt);
        if self.drag.as_ref().is_none_or(|d| d.what != Dragging::Turn) {
            self.turn.step(dt);
        }
        if self.here.target == 0.0 && self.here.value < 0.004 {
            return Ok(Next::Gone);
        }
        if self.glass.is_some()
            && let GlassState::Failed(why) = rf_glass::state(self.window.0.0 as isize)
        {
            log::warn!("the glass cannot be kept ({why}); the card has its own background");
            rf_glass::detach(self.window.0.0 as isize);
            self.glass = None;
            self.painter.without_glass(&self.gpu)?;
            self.close_drawn = 0.0;
        }
        let close = if self.close.at_rest() { self.close.target } else { unit(self.close.value) };
        let grown = if self.grown.at_rest() { 1.0 } else { unit(self.grown.value) };
        if (close, grown) != (self.close_drawn, self.grown_drawn) {
            self.painter.prepare(&self.gpu, close, grown)?;
            (self.close_drawn, self.grown_drawn) = (close, grown);
        }
        self.draw(self.interval)?;
        let settled = [&self.here, &self.close, &self.turn, &self.grown].iter().all(|s| s.at_rest()) && (self.push.value - self.push.target).abs() < 0.3;
        let moving = !settled || (!self.still && self.clock < 11.0);
        Ok(if moving { Next::Draw } else { Next::Sleep(self.leave_at.filter(|_| !held)) })
    }

    fn draw(&mut self, interval: u32) -> Result<()> {
        let here = self.here.value;
        let time = if self.still { FINAL } else { model_time(self.clock) };
        let rect = self.painter.card_rect();
        let (cx, cy) = ((rect.left + rect.right) as f32 / 2.0, (rect.top + rect.bottom) as f32 / 2.0);
        let (size, way) = if self.still { (1.0, 0.0) } else { (0.94 + 0.06 * here, (1.0 - here) * TRAVEL * self.scale * self.from) };
        let place = Matrix3x2 { M11: size, M12: 0.0, M21: 0.0, M22: size, M31: cx * (1.0 - size), M32: cy * (1.0 - size) + way + self.push.value };
        let opacity = unit(here * 1.25);
        if let Some(glass) = &mut self.glass {
            let shape = [rect.left as f32 * size + place.M31, rect.top as f32 * size + place.M32, (rect.right - rect.left) as f32 * size, (rect.bottom - rect.top) as f32 * size];
            if glass.shape != Some(shape) {
                glass.shape = Some(shape);
                let hwnd = self.window.0.0 as isize;
                rf_glass::set_options(hwnd, *glass);
                rf_glass::set_effects(hwnd, GlassEffects { opacity, ..Default::default() });
            }
        }
        // SAFETY: calls on live objects of this window; the matrix is copied.
        unsafe {
            let back: ID3D11Texture2D = self.swap_chain.GetBuffer(0)?;
            self.painter.paint(&self.gpu, &back, Shot { time, still: self.still, spin: self.turn.value })?;
            self.visual.SetTransform2(&place)?;
            self.fade.SetOpacity2(opacity)?;
            self.composition.Commit()?;
            self.swap_chain.Present(interval, DXGI_PRESENT(0)).ok()
        }
    }
}

/// Shows one card from its beginning to its end.
pub fn show(s: &Showing) -> Result<Ending> {
    let mut content = s.content.clone();
    let mut card = CardWindow::new(s, &content)?;
    let (mut frames, mut lost, mut again, begun) = (0u32, 0, false, Instant::now());
    let mut msg = MSG::default();
    loop {
        // SAFETY: `msg` outlives the calls.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    // For the loop that called us.
                    PostQuitMessage(msg.wParam.0 as i32);
                    return Ok(Ending::Quit);
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if SCREENS.swap(false, Ordering::Relaxed) && card.drag.is_none() && monitor(s.settings.monitor).is_ok_and(|m| m != card.monitor) {
            log::info!("the monitors changed; the card takes its place again");
            again = true;
        }
        match (s.update)() {
            Some(News::Say(new)) if new != content => {
                let had_level = content.level.is_some();
                content = new;
                again |= !card.say(s, &content, had_level)?;
            }
            // Two that come at the same moment: the first one can still be read.
            Some(News::Leave) => card.leave_at = Some(Instant::now().max(begun + READABLE)),
            _ => {}
        }
        if std::mem::take(&mut again) {
            let (clock, here, leave_at) = (card.clock, card.here, card.leave_at);
            // The new one stands in its place before the old one goes.
            let mut new = CardWindow::new(s, &content)?;
            new.go_on_from(clock, here, leave_at);
            new.step()?;
            card = new;
        }
        let step = if gpu::pretend_loss(frames) { Err(DXGI_ERROR_DEVICE_REMOVED.into()) } else { card.step() };
        match step {
            Ok(Next::Draw) => frames += 1,
            Ok(Next::Sleep(until)) => {
                let wait = until.map_or(u32::MAX, |t| t.saturating_duration_since(Instant::now()).as_millis() as u32 + 1);
                // SAFETY: waits for a message or the time, whichever comes first.
                if unsafe { MsgWaitForMultipleObjectsEx(None, wait, QS_ALLINPUT, MWMO_INPUTAVAILABLE) }.0 == u32::MAX {
                    return Err(Error::from_thread());
                }
            }
            Ok(Next::Gone) => break,
            // The driver was updated or restarted: everything is made again, a few times at most.
            Err(e) if lost < 3 && [DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET].contains(&e.code()) => {
                log::warn!("the graphics device was lost; the card is made again");
                lost += 1;
                let (clock, here, leave_at) = (card.clock, card.here, card.leave_at);
                drop(card);
                card = CardWindow::new(s, &content).or_else(|_| {
                    // A driver that starts again needs a moment.
                    std::thread::sleep(Duration::from_millis(700));
                    CardWindow::new(s, &content)
                })?;
                card.go_on_from(clock, here, leave_at);
            }
            Err(e) => return Err(e),
        }
    }
    log::info!("a card was shown: {frames} frames in {:.1} s", begun.elapsed().as_secs_f32());
    Ok(card.ending)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_are_limited_on_every_screen() {
        assert_eq!([60, 59, 120, 144, 240].map(|hz| refreshes(hz, 60)), [1, 1, 2, 2, 4]);
        assert_eq!([60, 120, 144, 30].map(|hz| refreshes(hz, 30)), [2, 4, 4, 1]);
    }
}
