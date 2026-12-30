//! The settings window. It lives in a process of its own (`child.rs`), draws only when something changes, and everything it made is let go
//! when it closes.

pub mod drawings;
mod pages;
mod preview;
mod ui;

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::time::Instant;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_ALPHA_MODE_IGNORE, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    DXGI_ERROR_DEVICE_REMOVED, DXGI_MWA_NO_ALT_ENTER, DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIFactory2,
    IDXGISwapChain1,
};
use windows::Win32::Graphics::Gdi::{
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, CreateSolidBrush, DEFAULT_CHARSET, DeleteObject, GetMonitorInfoW, HBRUSH, HDC, HFONT, MONITOR_DEFAULTTOPRIMARY, MONITORINFO,
    MonitorFromPoint, OUT_DEFAULT_PRECIS, ScreenToClient, SetBkColor, SetTextColor, ValidateRect,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{EM_SETLIMITTEXT, EM_SETSEL, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, ReleaseCapture, SetCapture, SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_ESCAPE, VK_RETURN, VK_SHIFT, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::*;
#[cfg(debug_assertions)]
use windows::core::Interface;
use windows::core::{HSTRING, PCWSTR, Result, w};

pub use pages::{Ask, Page};
use pages::{FIELD, Model};
use drawings::{Desk, own_wallpaper};
use preview::Preview;
use ui::{Event, Ui, id, pixels};

use crate::card::gpu::{Gpu, bitmap, pretend_loss};
use crate::card::models::Kind;
use crate::card::window::animations_off;
use crate::config::{self, Settings};
use crate::devices::{self, Device, Seen};
use crate::lang::Lang;
use crate::look::{Look, Theme};
use crate::sound::Player;
use crate::{autostart, icon};

const CLASS: PCWSTR = w!("RustyPop.Settings");
const WM_FRONT: u32 = WM_APP + 1;
const WM_FILE_CHANGED: u32 = WM_APP + 2;
const WM_SEEN: u32 = WM_APP + 3;
const WM_LOOK: u32 = WM_APP + 4;

/// The open window, or 0.
static WINDOW: AtomicIsize = AtomicIsize::new(0);
/// The program ends: a window that is just opening has to know it too.
static ENDING: AtomicBool = AtomicBool::new(false);
/// A new look on its way to the window.
static LOOK: Mutex<Option<(Look, Lang)>> = Mutex::new(None);

pub struct Start {
    pub file: Option<PathBuf>,
    pub look: Look,
    pub lang: Lang,
}

fn post(message: u32) {
    let hwnd = HWND(WINDOW.load(Ordering::Acquire) as *mut _);
    if hwnd.is_invalid() {
        return;
    }
    // SAFETY: posting to a window that is gone fails and does nothing.
    let _ = unsafe { PostMessageW(Some(hwnd), message, WPARAM(0), LPARAM(0)) };
}

pub fn to_front() {
    post(WM_FRONT);
}

/// For good.
pub fn close() {
    ENDING.store(true, Ordering::Release);
    post(WM_CLOSE);
}

/// Somebody else has changed the file.
pub fn file_changed() {
    post(WM_FILE_CHANGED);
}

/// A device came or went.
pub fn devices_changed() {
    post(WM_SEEN);
}

pub fn look_changed(look: &Look, lang: Lang) {
    // Kept also while there is no window: one may be just opening.
    *LOOK.lock().unwrap_or_else(|e| e.into_inner()) = Some((look.clone(), lang));
    post(WM_LOOK);
}

/// Windows' own field for text: it knows every keyboard, the clipboard and undo.
struct Field {
    window: HWND,
    font: HFONT,
}

impl Drop for Field {
    fn drop(&mut self) {
        // SAFETY: our own window and font; the window goes first, because it draws with the font.
        unsafe {
            let _ = DestroyWindow(self.window);
            let _ = DeleteObject(self.font.into());
        }
    }
}

struct Panel {
    hwnd: Option<HWND>,
    ui: Ui,
    m: Model,
    preview: Preview,
    target: Option<ID2D1Bitmap1>,
    swap_chain: Option<IDXGISwapChain1>,
    /// Logical pixels.
    size: [f32; 2],
    scale: f32,
    events: VecDeque<Event>,
    last: Instant,
    /// Something is to be drawn.
    due: bool,
    lost: u32,
    drawn: u32,
    /// Both buffers show the page as it is: only the card has to be drawn again.
    settled: bool,
    /// Seconds between two pictures, when it is not a window that is drawn but a film.
    step: Option<f32>,
    /// The language of the window's title.
    shown_lang: Lang,
    field: Option<Field>,
    ask: Box<dyn Fn(Ask)>,
}

thread_local! {
    static PANEL: RefCell<Option<Panel>> = const { RefCell::new(None) };
    /// The colours of the field: asked for while the panel is at work.
    static FIELD_COLORS: Cell<(COLORREF, COLORREF, HBRUSH)> = const { Cell::new((COLORREF(0), COLORREF(0), HBRUSH(std::ptr::null_mut()))) };
}

fn with<T>(f: impl FnOnce(&mut Panel) -> T) -> Option<T> {
    // Messages that Windows sends while the panel is at work are none it waits for.
    PANEL.with(|p| p.try_borrow_mut().ok()?.as_mut().map(f))
}

impl Panel {
    fn new(m: Model, hwnd: Option<HWND>, size: [u32; 2], scale: f32, still: bool, ask: Box<dyn Fn(Ask)>) -> Result<Panel> {
        let ui = Ui::new(Gpu::new()?, &m.look, still)?;
        let mut p = Panel {
            shown_lang: m.lang,
            hwnd,
            ui,
            m,
            preview: Preview::default(),
            target: None,
            swap_chain: None,
            size: [0.0; 2],
            scale,
            events: VecDeque::new(),
            last: Instant::now(),
            due: true,
            lost: 0,
            drawn: 0,
            settled: false,
            step: None,
            field: None,
            ask,
        };
        p.preview.play();
        p.set_size(size)?;
        Ok(p)
    }

    /// Takes the window's new size in pixels.
    fn set_size(&mut self, size: [u32; 2]) -> Result<()> {
        let size = size.map(|v| v.max(1));
        self.size = size.map(|v| v as f32 / self.scale);
        (self.due, self.settled) = (true, false);
        let Some(hwnd) = self.hwnd else { return Ok(()) };
        // SAFETY: calls on live objects; nothing holds the old buffer when it is let go for the new one.
        unsafe {
            self.ui.gpu.d2d.SetTarget(None);
            self.target = None;
            let swap_chain = match &self.swap_chain {
                Some(s) => {
                    self.ui.gpu.context.ClearState();
                    s.ResizeBuffers(2, size[0], size[1], DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
                    s.clone()
                }
                None => {
                    // The older kind, with one buffer, can leave the window blank for good: Windows then takes it for covered
                    // (DXGI_STATUS_OCCLUDED) and drops every picture. The two buffers of this one keep their pictures.
                    let desc = DXGI_SWAP_CHAIN_DESC1 {
                        Width: size[0],
                        Height: size[1],
                        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                        BufferCount: 2,
                        Scaling: DXGI_SCALING_STRETCH,
                        SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                        AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                        ..Default::default()
                    };
                    let factory: IDXGIFactory2 = self.ui.gpu.dxgi.GetAdapter()?.GetParent()?;
                    let s = factory.CreateSwapChainForHwnd(&self.ui.gpu.device, hwnd, &desc, None, None)?;
                    factory.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER)?;
                    s
                }
            };
            let back: ID3D11Texture2D = swap_chain.GetBuffer(0)?;
            self.target = Some(bitmap(&self.ui.gpu, &back, self.scale, true)?);
            self.swap_chain = Some(swap_chain);
        }
        Ok(())
    }

    fn idle(&self) -> bool {
        !self.due && self.events.is_empty() && !self.ui.moving && !self.preview.playing
    }

    fn draw(&mut self) -> Result<()> {
        let now = Instant::now();
        let dt = self.step.unwrap_or_else(|| (now - self.last).as_secs_f32().min(0.05));
        self.last = now;
        let same_page = self.preview.playing && self.m.spec().is_some() && !self.due && self.events.is_empty() && !self.ui.moving;
        self.due = false;
        // The other buffer still has the page from before its last change: it is drawn whole once.
        let only_card = same_page && self.settled;
        self.settled = same_page;
        if only_card {
            self.frame(dt, true)?;
        } else {
            while let Some(e) = self.events.pop_front() {
                if !self.ui.take(e) {
                    break;
                }
            }
            for round in 0..4 {
                self.frame(if round == 0 { dt } else { 0.0 }, false)?;
                if std::mem::take(&mut self.m.replay) {
                    self.preview.play();
                }
                if !self.ui.again {
                    break;
                }
            }
            if !self.ui.held() {
                self.m.save();
            }
            self.place_field();
            if self.shown_lang != self.m.lang {
                self.shown_lang = self.m.lang;
                if let Some(h) = self.hwnd {
                    // SAFETY: our own window; the string outlives the call.
                    let _ = unsafe { SetWindowTextW(h, &HSTRING::from(title(self.shown_lang))) };
                }
            }
            if let Some(ask) = self.m.ask.take() {
                self.m.save();
                (self.ask)(ask);
            }
        }
        if let Some(s) = &self.swap_chain {
            // SAFETY: a live swap chain; it waits for the screen, which is what limits the drawing.
            unsafe { s.Present(1, DXGI_PRESENT(0)).ok()? };
        }
        Ok(())
    }

    fn frame(&mut self, dt: f32, only_card: bool) -> Result<()> {
        let Panel { hwnd, ui, m, preview, target, size, scale, .. } = self;
        let stage = m.stage_area(*size);
        // The desktop, as wide as the widest place where it is shown.
        let wide = ((stage.map_or(pages::column(*size)[1], |s| s[2])) * *scale).clamp(320.0, 2560.0) as u32;
        if ui.desk.as_ref().is_none_or(|d| d.size[0] * 7 < wide * 5) {
            // Only in the window it is the user's own.
            let own = if hwnd.is_some() { own_wallpaper() } else { None };
            ui.desk = Some(Desk::new(&ui.gpu, [wide, wide * 9 / 16], own.as_deref())?);
        }
        match (m.spec(), stage) {
            (Some(spec), Some(stage)) => {
                // While the scale is being dragged the picture is only stretched.
                if !ui.held() {
                    preview.percent = m.settings.card_scale;
                }
                preview.place = (m.settings.position, m.settings.own_position);
                preview.step(&ui.gpu, spec, &m.look, (stage, *scale), ui.desk.as_ref(), (dt, ui.still))?;
            }
            _ => preview.playing = false,
        }
        let d = ui.gpu.d2d.clone();
        let c = ui.colors.ground;
        // SAFETY: calls on live objects; the drawing that is begun is ended.
        unsafe {
            d.SetDpi(96.0 * *scale, 96.0 * *scale);
            match target {
                Some(t) => d.SetTarget(&*t),
                None => d.SetTarget(None),
            }
            d.BeginDraw();
        }
        let mut shown = Ok(());
        if only_card {
            if let Some(stage) = stage {
                shown = preview.show(ui, stage, m.settings.card_scale, Some(m.stage_buttons(stage)));
            }
        } else {
            // SAFETY: as above.
            unsafe { d.Clear(Some(&D2D1_COLOR_F { r: c.r as f32 / 255.0, g: c.g as f32 / 255.0, b: c.b as f32 / 255.0, a: 1.0 })) };
            ui.begin(dt);
            let percent = m.settings.card_scale;
            pages::window(ui, m, *size, |ui, stage| shown = preview.show(ui, stage, percent, None));
            ui.end();
        }
        // SAFETY: ends what was begun above.
        unsafe {
            let ended = d.EndDraw(None, None);
            d.SetTarget(None);
            shown.and(ended)
        }
    }

    /// The graphics device was lost: everything on it is made again.
    fn renew(&mut self) -> Result<()> {
        self.preview.forget();
        (self.target, self.swap_chain) = (None, None);
        self.ui = Ui::new(Gpu::new()?, &self.m.look, self.ui.still)?;
        self.set_size(self.size.map(|v| (v * self.scale).round() as u32))
    }

    /// Draws; what cannot be drawn after a few attempts closes the window.
    fn show(&mut self) {
        // SAFETY: a question about our own window.
        if self.hwnd.is_some_and(|h| unsafe { IsIconic(h) }.as_bool()) {
            (self.due, self.preview.playing, self.ui.moving) = (false, false, false);
            self.events.clear();
            return;
        }
        self.drawn += 1;
        let drawn = if pretend_loss(self.drawn) { Err(DXGI_ERROR_DEVICE_REMOVED.into()) } else { self.draw() };
        match drawn {
            Ok(()) => self.lost = 0,
            Err(e) => {
                log::warn!("the settings could not be drawn: {e}");
                self.lost += 1;
                if (self.lost > 3 || self.renew().is_err()) && let Some(h) = self.hwnd {
                    // SAFETY: posting to our own window.
                    let _ = unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) };
                    (self.due, self.preview.playing, self.ui.moving) = (false, false, false);
                }
            }
        }
    }

    /// Puts Windows' field where the page has left room for it.
    fn place_field(&mut self) {
        let Some(hwnd) = self.hwnd else { return };
        let Some(a) = self.m.field else {
            if self.field.take().is_some() {
                // SAFETY: our own window gets the keyboard back.
                let _ = unsafe { SetFocus(Some(hwnd)) };
            }
            return;
        };
        if self.field.is_none() {
            match self.make_field(hwnd) {
                Ok(f) => self.field = Some(f),
                Err(e) => return log::warn!("there is no field for the name: {e}"),
            }
        }
        let Some(f) = &self.field else { return };
        let line = 20.0 * self.ui.text_scale;
        let r = pixels([a[0] + 12.0, a[1] + (a[3] - line) / 2.0, a[2] - 24.0, line], self.scale);
        let top = self.m.stage_area(self.size).map_or(0.0, |s| s[1] + s[3] + 12.0);
        let seen = a[1] >= top && a[1] + a[3] <= self.size[1];
        // SAFETY: our own child window; asking for the focus only when it is not there yet.
        unsafe {
            let _ = SetWindowPos(f.window, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE | if seen { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW });
            let has = GetFocus() == f.window;
            let wants = self.ui.focus == Some(id(FIELD)) && seen;
            if wants && !has {
                let _ = SetFocus(Some(f.window));
                if self.ui.keyboard {
                    SendMessageW(f.window, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                }
            } else if has && !wants {
                let _ = SetFocus(Some(hwnd));
            }
            // Undoing everything gives the old name back.
            let text = self.m.field_text();
            if !has && !wants && window_text(f.window) != text {
                let _ = SetWindowTextW(f.window, &HSTRING::from(text));
            }
        }
    }

    fn make_field(&self, hwnd: HWND) -> Result<Field> {
        let c = self.ui.colors;
        // The colour of the field's ground as it is drawn: the control's thin colour over the card.
        let mix = |t: u8, g: u8| ((t as u32 * c.control.a as u32 + g as u32 * (255 - c.control.a as u32)) / 255) as u8;
        let ground = [mix(c.control.r, c.card.r), mix(c.control.g, c.card.g), mix(c.control.b, c.card.b)];
        let color = |v: [u8; 3]| COLORREF(v[0] as u32 | (v[1] as u32) << 8 | (v[2] as u32) << 16);
        // SAFETY: the strings outlive their calls; the old brush is let go only after its successor is in place.
        unsafe {
            let old = FIELD_COLORS.replace((color([c.text.r, c.text.g, c.text.b]), color(ground), CreateSolidBrush(color(ground))));
            if !old.2.is_invalid() {
                let _ = DeleteObject(old.2.into());
            }
            let window = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("EDIT"),
                &HSTRING::from(self.m.field_text()),
                WS_CHILD | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                0,
                0,
                0,
                0,
                Some(hwnd),
                None,
                Some(GetModuleHandleW(None)?.into()),
                None,
            )?;
            let height = -(14.5 * self.ui.text_scale * self.scale).round() as i32;
            let font = CreateFontW(height, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, &HSTRING::from(&self.m.look.font));
            SendMessageW(window, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(0)));
            SendMessageW(window, EM_SETLIMITTEXT, Some(WPARAM(60)), None);
            Ok(Field { window, font })
        }
    }

    fn set_look(&mut self, look: Look, lang: Lang) {
        self.m.lang = lang;
        self.due = true;
        if look == self.m.look {
            return;
        }
        self.m.look = look;
        self.ui.set_look(&self.m.look);
        self.preview.forget();
        // Made again with the new colours.
        self.field = None;
        self.due = true;
        if let Some(h) = self.hwnd {
            dark_title(h, self.m.look.theme != Theme::Light);
        }
    }
}

fn title(lang: Lang) -> &'static str {
    lang.t("RustyPop settings")
}

fn window_text(hwnd: HWND) -> String {
    let mut text = [0u16; 128];
    // SAFETY: the buffer is given with its length.
    let n = unsafe { GetWindowTextW(hwnd, &mut text) };
    String::from_utf16_lossy(&text[..n.max(0) as usize])
}

fn dark_title(hwnd: HWND, dark: bool) {
    let on = windows::core::BOOL::from(dark);
    // SAFETY: the value is one BOOL, as this attribute wants. A Windows that does not know it leaves the title as it is.
    let _ = unsafe { DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const on).cast(), size_of_val(&on) as u32) };
}

struct Monitor {
    work: RECT,
    dpi: u32,
}

fn monitor() -> Result<Monitor> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let (mut dpi, mut same) = (96, 96);
    // SAFETY: the structures outlive the calls.
    unsafe {
        let m = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        GetMonitorInfoW(m, &mut info).ok()?;
        GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dpi, &mut same)?;
    }
    Ok(Monitor { work: info.rcWork, dpi })
}

fn model(start: Start, settings: Settings, seen: Vec<Seen>, monitor: &Monitor) -> Model {
    let scale = monitor.dpi as f32 / 96.0;
    Model {
        news: settings.has_news(),
        settings,
        file: start.file,
        look: start.look,
        lang: start.lang,
        page: Page::Card,
        detail: None,
        shown: Kind::Buds,
        seen,
        autostart: autostart::is_on(autostart::name()),
        welcome: false,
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
        work: [(monitor.work.right - monitor.work.left) as f32 / scale, (monitor.work.bottom - monitor.work.top) as f32 / scale],
    }
}

/// The window's inner size in logical pixels.
pub const SIZE: [f32; 2] = [940.0, 720.0];
const LEAST: [f32; 2] = [820.0, 540.0];

/// Shows the window until it is closed. `ask` is called with what only the program beside the clock can do.
pub fn run(start: Start, ask: Box<dyn Fn(Ask)>) -> Result<()> {
    let monitor = monitor()?;
    let scale = monitor.dpi as f32 / 96.0;
    let settings = start.file.as_deref().map_or_else(Settings::default, |f| config::load(f).settings);
    let title = HSTRING::from(title(start.lang));
    let m = model(start, settings, devices::seen(), &monitor);
    // SAFETY: constant names and a procedure that lives as long as the program. Registering the class again fails and does no harm.
    let hwnd = unsafe {
        let module = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: module, hCursor: LoadCursorW(None, IDC_ARROW)?, lpszClassName: CLASS, ..Default::default() });
        let style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
        let mut r = RECT { right: (SIZE[0] * scale) as i32, bottom: (SIZE[1] * scale) as i32, ..Default::default() };
        AdjustWindowRectExForDpi(&mut r, style, false, WINDOW_EX_STYLE(0), monitor.dpi)?;
        let room = monitor.work;
        let (w, h) = ((r.right - r.left).min(room.right - room.left), (r.bottom - r.top).min(room.bottom - room.top));
        let (x, y) = (room.left + (room.right - room.left - w) / 2, room.top + (room.bottom - room.top - h) / 2);
        CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, &title, style, x, y, w, h, None, None, Some(module), None)?
    };
    dark_title(hwnd, m.look.theme != Theme::Light);
    let icons = icon::set(hwnd);
    let mut r = RECT::default();
    // SAFETY: our own window.
    unsafe { GetClientRect(hwnd, &mut r)? };
    let mut panel = Panel::new(m, Some(hwnd), [r.right as u32, r.bottom as u32], scale, animations_off(), ask)?;
    // The first picture is there before the window is.
    panel.draw()?;
    PANEL.set(Some(panel));
    WINDOW.store(hwnd.0 as isize, Ordering::Release);
    // What was said while it was being made.
    post(WM_LOOK);
    post(WM_SEEN);
    if ENDING.load(Ordering::Acquire) {
        post(WM_CLOSE);
    }
    // SAFETY: our own window; the program that started us let us take the foreground.
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
    let mut msg = MSG::default();
    loop {
        // SAFETY: `msg` outlives the calls.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    drop(icons);
                    return Ok(());
                }
                if !leaves_field(&msg, hwnd) {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
        if with(|p| if p.idle() { true } else { p.show(); false }) != Some(false) {
            // SAFETY: sleeps until the next message.
            let _ = unsafe { WaitMessage() };
        }
    }
}

/// Tab, Enter and Escape in the field belong to the window.
fn leaves_field(msg: &MSG, hwnd: HWND) -> bool {
    let key = msg.wParam.0 as u16;
    if msg.message != WM_KEYDOWN || msg.hwnd == hwnd || ![VK_TAB.0, VK_RETURN.0, VK_ESCAPE.0].contains(&key) {
        return false;
    }
    // SAFETY: a question about the keyboard, and our own window.
    let shift = unsafe {
        let _ = SetFocus(Some(hwnd));
        GetKeyState(VK_SHIFT.0.into()) < 0
    };
    with(|p| {
        if key == VK_TAB.0 {
            p.events.push_back(Event::Key(key, shift));
        } else {
            (p.ui.focus, p.due) = (None, true);
        }
    });
    true
}

extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let at = |p: &Panel| ((lp.0 as i16) as f32 / p.scale, ((lp.0 >> 16) as i16) as f32 / p.scale);
    match msg {
        WM_MOUSEMOVE => {
            let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
            // SAFETY: the structure outlives the call.
            let _ = unsafe { TrackMouseEvent(&mut track) };
            with(|p| {
                let (x, y) = at(p);
                // Of many moves in a row only the last one matters.
                if let Some(Event::Move(..)) = p.events.back() {
                    p.events.pop_back();
                }
                p.events.push_back(Event::Move(x, y));
            });
        }
        WM_MOUSELEAVE => drop(with(|p| p.events.push_back(Event::Leave))),
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            // SAFETY: our own window; the mouse is given back with the button.
            unsafe {
                SetCapture(hwnd);
                if GetFocus() != hwnd {
                    let _ = SetFocus(Some(hwnd));
                }
            }
            with(|p| {
                let (x, y) = at(p);
                p.events.push_back(Event::Down(x, y));
            });
        }
        WM_LBUTTONUP => {
            with(|p| {
                let (x, y) = at(p);
                p.events.push_back(Event::Up(x, y));
            });
            // SAFETY: the mouse taken above.
            let _ = unsafe { ReleaseCapture() };
        }
        WM_CAPTURECHANGED => drop(with(|p| {
            if p.ui.held() && !p.events.iter().any(|e| matches!(e, Event::Up(..))) {
                // Taken away in the middle: that is no click.
                p.events.push_back(Event::Up(-1e4, -1e4));
            }
        })),
        WM_MOUSEWHEEL => {
            let mut lines = 3u32;
            // SAFETY: this question writes one number.
            let _ = unsafe { SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, Some((&raw mut lines).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
            let by = -((wp.0 >> 16) as i16 as f32) / 120.0 * lines.clamp(1, 20) as f32 * 32.0;
            let mut m = POINT { x: lp.0 as i16 as i32, y: (lp.0 >> 16) as i16 as i32 };
            // SAFETY: our own window; the point outlives the call.
            let _ = unsafe { ScreenToClient(hwnd, &mut m) };
            with(|p| p.events.push_back(Event::Wheel(by)));
        }
        WM_KEYDOWN => {
            // SAFETY: a question about the keyboard.
            let shift = unsafe { GetKeyState(VK_SHIFT.0.into()) } < 0;
            with(|p| {
                if wp.0 as u16 == VK_ESCAPE.0 {
                    (p.m.detail, p.m.news, p.due) = (None, false, true);
                } else {
                    p.events.push_back(Event::Key(wp.0 as u16, shift));
                }
            });
        }
        WM_COMMAND if lp.0 != 0 => {
            let field = HWND(lp.0 as *mut _);
            with(|p| match (wp.0 >> 16) as u32 {
                EN_CHANGE => {
                    p.m.rename(&window_text(field));
                    p.due = true;
                }
                EN_SETFOCUS => (p.ui.focus, p.ui.keyboard, p.due) = (Some(id(FIELD)), false, true),
                EN_KILLFOCUS => {
                    if p.ui.focus == Some(id(FIELD)) {
                        p.ui.focus = None;
                    }
                    p.due = true;
                }
                _ => {}
            });
        }
        WM_CTLCOLOREDIT => {
            let (text, ground, brush) = FIELD_COLORS.get();
            // SAFETY: the device context Windows gives for this very message.
            unsafe {
                SetTextColor(HDC(wp.0 as *mut _), text);
                SetBkColor(HDC(wp.0 as *mut _), ground);
            }
            return LRESULT(brush.0 as isize);
        }
        WM_SIZE if wp.0 as u32 != SIZE_MINIMIZED => drop(with(|p| {
            if let Err(e) = p.set_size([lp.0 as u32 & 0xffff, lp.0 as u32 >> 16]) {
                log::warn!("the settings cannot take their new size: {e}");
                p.due = true;
            }
            // While the user drags the edge only messages come here.
            p.show();
        })),
        WM_PAINT => {
            // SAFETY: our own window; the picture is drawn below.
            let _ = unsafe { ValidateRect(Some(hwnd), None) };
            with(|p| {
                p.due = true;
                p.show();
            });
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_GETMINMAXINFO => {
            let least = with(|p| LEAST.map(|v| (v * p.scale) as i32)).unwrap_or(LEAST.map(|v| v as i32));
            // SAFETY: with this message `lp` points to this structure.
            unsafe { (*(lp.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: least[0], y: least[1] } };
        }
        WM_DPICHANGED => {
            with(|p| {
                p.scale = (wp.0 & 0xffff) as f32 / 96.0;
                p.field = None;
            });
            // SAFETY: with this message `lp` points to the rectangle Windows suggests.
            unsafe {
                let r = *(lp.0 as *const RECT);
                let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
        WM_ACTIVATE if wp.0 & 0xffff != 0 => drop(with(|p| {
            // It may have been switched off in Windows' settings meanwhile.
            (p.m.autostart, p.due) = (autostart::is_on(autostart::name()), true);
            p.m.read_log();
        })),
        // SAFETY: our own window.
        WM_FRONT => unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            let _ = SetForegroundWindow(hwnd);
        },
        WM_FILE_CHANGED => drop(with(|p| {
            if let Some(f) = &p.m.file {
                p.m.settings = config::load(f).settings;
                p.due = true;
            }
        })),
        WM_SEEN => drop(with(|p| {
            p.m.seen = devices::seen();
            p.due = true;
        })),
        WM_LOOK => {
            let new = LOOK.lock().unwrap_or_else(|e| e.into_inner()).take();
            if let Some((look, lang)) = new {
                with(|p| p.set_look(look, lang));
            }
        }
        WM_CLOSE => {
            // What draws into the window goes before it.
            let panel = PANEL.with(|p| p.try_borrow_mut().ok().and_then(|mut p| p.take()));
            if let Some(mut p) = panel {
                p.m.save();
            }
            // SAFETY: our own window, on its own thread.
            let _ = unsafe { DestroyWindow(hwnd) };
        }
        // SAFETY: ends this thread's message loop.
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        // SAFETY: the arguments are the ones we were called with.
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}

/// Draws a page into a file, without a window. With `detail` the first thing of its list is open. The size is in logical pixels. The devices are made up.
pub fn picture(page: Page, detail: bool, start: Start, settings: Settings, (size, scale, scroll): ([f32; 2], f32, f32), out: &Path) -> Result<()> {
    let mut m = model(start, settings, made_up_devices(), &Monitor { work: RECT { right: 1920, bottom: 1032, ..Default::default() }, dpi: 96 });
    m.page = page;
    m.log = ["13:20:24 INFO  a card was shown: 264 frames in 4.4 s", "13:20:19 INFO  arrived: usb (Volume), battery not known", "13:13:53 WARN  the settings could not be drawn: 0x887A0005", "13:13:30 ERROR the log cannot be copied", concat!("13:12:02 INFO  RustyPop ", env!("CARGO_PKG_VERSION"), " starts (language: es)")].map(|l| format!("2026-12-29 {l}")).into();
    m.detail = detail.then(|| if page == Page::Kinds { pages::Detail::Kind(Kind::Headset) } else { pages::Detail::Device("1".into()) });
    let size = size.map(|v| (v * scale) as u32);
    let mut panel = Panel::new(m, None, size, scale, true, Box::new(|_| {}))?;
    let gpu = panel.ui.gpu.clone();
    crate::card::picture::save_drawn(&gpu, size, out, |target| {
        panel.target = Some(bitmap(&gpu, target, scale, true)?);
        panel.draw()?;
        panel.events.push_back(Event::Wheel(scroll));
        panel.draw()?;
        panel.draw()
    })
}

fn made_up_devices() -> Vec<Seen> {
    let of = |key: &str, name: &str, kind, connected, battery| Seen { connected, device: Device { key: key.into(), name: Some(name.into()), kind, bluetooth: true, battery, ..Device::default() } };
    vec![
        of("1", "Wireless Controller", Kind::Gamepad, true, Some(70)),
        of("2", "Travel Mouse", Kind::Mouse, true, None),
        of("3", "Buds", Kind::Buds, false, None),
        of("5", "Buds", Kind::Buds, false, None),
        of("4", "Phone", Kind::Phone, false, None),
    ]
}

/// What the mouse does in a film of the settings: at this second it clicks here (logical pixels), or turns the wheel this far there.
#[cfg(debug_assertions)]
pub type Click = (f32, [f32; 2], Option<f32>);

/// The settings while somebody uses them, without a window: `each` gets every picture.
#[cfg(debug_assertions)]
pub fn film(start: Start, settings: Settings, (scale, frames, step): (f32, u32, f32), clicks: &[Click], mut each: impl FnMut(Vec<u8>, [u32; 2])) -> Result<()> {
    use crate::card::picture::Canvas;
    let m = model(start, settings, made_up_devices(), &Monitor { work: RECT { right: 1920, bottom: 1032, ..Default::default() }, dpi: 96 });
    let size = SIZE.map(|v| (v * scale) as u32);
    let mut panel = Panel::new(m, None, size, scale, false, Box::new(|_| {}))?;
    let canvas = Canvas::new(&panel.ui.gpu, size)?;
    panel.target = Some(bitmap(&panel.ui.gpu, &canvas.target, scale, true)?);
    panel.step = Some(step);
    let mut mouse = [SIZE[0] * 0.62, SIZE[1] * 0.93];
    let mut done = 0;
    for i in 0..frames {
        let now = i as f32 * step;
        if let Some((at, to, wheel)) = clicks.get(done) {
            // It is on its way for the last 0.6 seconds, and slows down where it goes.
            if *at - now < 0.6 {
                mouse = [0, 1].map(|k| mouse[k] + (to[k] - mouse[k]) * (step * 9.0).min(1.0));
            }
            if now >= *at {
                mouse = *to;
                panel.events.push_back(Event::Move(to[0], to[1]));
                match wheel {
                    Some(by) => panel.events.push_back(Event::Wheel(*by)),
                    None => panel.events.extend([Event::Down(to[0], to[1]), Event::Up(to[0], to[1])]),
                }
                done += 1;
            } else {
                panel.events.push_back(Event::Move(mouse[0], mouse[1]));
            }
        }
        panel.due = true;
        panel.draw()?;
        // The mouse, which in a window is Windows' own.
        let d = panel.ui.gpu.d2d.clone();
        // SAFETY: calls on live objects; the drawing that is begun is ended.
        unsafe {
            d.SetTarget(panel.target.as_ref().map(|t| t.cast::<windows::Win32::Graphics::Direct2D::ID2D1Image>()).transpose()?.as_ref());
            d.BeginDraw();
            let clicked = clicks.iter().any(|c| c.2.is_none() && (0.0..0.25).contains(&(now - c.0)));
            let c = |v| crate::look::Color { r: v, g: v, b: v, a: 255 };
            panel.ui.dot(mouse[0], mouse[1], if clicked { 13.0 } else { 9.0 }, c(0), 0.35);
            panel.ui.dot(mouse[0], mouse[1], if clicked { 11.0 } else { 7.0 }, c(255), 0.85);
            d.EndDraw(None, None)?;
            d.SetTarget(None);
        }
        each(canvas.pixels(&panel.ui.gpu)?, size);
    }
    Ok(())
}
