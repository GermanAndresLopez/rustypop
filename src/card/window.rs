//! The window a card is shown in: borderless, on top, never in focus, and transparent around the card.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Graphics::DirectComposition::{DCompositionCreateDevice, IDCompositionDevice, IDCompositionEffectGroup, IDCompositionTarget, IDCompositionVisual};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIFactory2, IDXGISwapChain1,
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
use super::gpu::Gpu;
use super::models::Kind;
use super::painter::{Card, Painter};
use super::place::{self, Rect};
use super::scene::Shot;
use super::{Content, Layout, MARGIN, Skin};
use crate::config::{FrameRate, MonitorChoice, Settings};
use crate::look::Look;

const CLASS: PCWSTR = w!("RustyPop.Card");
/// Logical pixels the card travels when it comes and goes.
const TRAVEL: f32 = 90.0;

/// What there is to do next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// Draw again at once: the drawing itself waits for the screen.
    Draw,
    /// Nothing moves until then. `None`: until something happens.
    Sleep(Option<Instant>),
    /// The card is gone.
    Gone,
}

/// The window, taken down with the card.
struct Window(HWND);

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: our own window, made and dropped on the same thread.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

pub struct CardWindow {
    painter: Painter,
    swap_chain: IDXGISwapChain1,
    composition: IDCompositionDevice,
    visual: IDCompositionVisual,
    fade: IDCompositionEffectGroup,
    _target: IDCompositionTarget,
    gpu: Gpu,
    size: [u32; 2],
    scale: f32,
    /// 1: comes from below, -1: from above.
    from: f32,
    /// Screen refreshes for each frame.
    interval: u32,
    /// Windows' animations are off.
    still: bool,
    here: Spring,
    clock: f32,
    last: Instant,
    leave_at: Option<Instant>,
    // Last: the window goes after everything that draws into it.
    window: Window,
}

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

fn animations_off() -> bool {
    let mut on = windows::core::BOOL(1);
    // SAFETY: this question writes one BOOL.
    let asked = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    asked.is_ok() && !on.as_bool()
}

extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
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
        Ok(Window(CreateWindowExW(ex, CLASS, w!("RustyPop"), WS_POPUP, r.x, r.y, r.w, r.h, None, None, Some(module), None)?))
    }
}

impl CardWindow {
    pub fn new(kind: Kind, content: &Content, settings: &Settings, look: &Look) -> Result<CardWindow> {
        let monitor = monitor(settings.monitor)?;
        let scale = monitor.scale;
        let layout = Layout::new(settings.card_size, content.level.is_some(), look.text_percent as f32 / 100.0);
        let card = place::card(monitor.work, layout.size, scale, settings.position);
        let size = layout.window_size().map(|v| (v * scale).ceil() as u32);
        let px = |v: f32| (v * scale).round() as i32;
        let window = make_window(Rect { x: card.x - px(MARGIN[0]), y: card.y - px(MARGIN[1]), w: size[0] as i32, h: size[1] as i32 })?;

        let gpu = Gpu::new()?;
        let painter = Painter::new(&gpu, &Card { kind, content, layout, skin: Skin::new(settings.card_style, look), font: &look.font, scale })?;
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
        let frames = match settings.frame_rate {
            FrameRate::Sixty => 60,
            FrameRate::Thirty => 30,
            FrameRate::Auto => if on_battery() { 30 } else { 60 },
        };
        let mut here = Spring::new(0.0, 0.42);
        here.target = 1.0;
        let now = Instant::now();
        let out = CardWindow {
            painter,
            swap_chain,
            composition,
            visual,
            fade,
            _target: target,
            gpu,
            size,
            scale,
            from: if place::from_top(settings.position) { -1.0 } else { 1.0 },
            interval: refreshes(monitor.refresh, frames),
            still: animations_off(),
            here,
            clock: 0.0,
            last: now,
            leave_at: (settings.duration_seconds > 0).then(|| now + Duration::from_secs(settings.duration_seconds.into())),
            window,
        };
        // The first picture is there before the window is.
        out.draw(1)?;
        // SAFETY: our own window; shown without taking the focus.
        let _ = unsafe { ShowWindow(out.window.0, SW_SHOWNOACTIVATE) };
        Ok(out)
    }

    /// Moves everything on to now and draws it.
    pub fn step(&mut self) -> Result<Next> {
        let now = Instant::now();
        // A long pause is not made up for.
        let dt = (now - self.last).as_secs_f32().min(0.05);
        self.last = now;
        self.clock += dt;
        if self.leave_at.is_some_and(|t| now >= t) {
            self.leave_at = None;
            (self.here.target, self.here.response) = (0.0, 0.32);
        }
        self.here.step(dt);
        if self.here.target == 0.0 && self.here.value < 0.004 {
            return Ok(Next::Gone);
        }
        self.draw(self.interval)?;
        let moving = !self.here.at_rest() || (!self.still && self.clock < 11.0);
        Ok(if moving { Next::Draw } else { Next::Sleep(self.leave_at) })
    }

    fn draw(&self, interval: u32) -> Result<()> {
        let here = self.here.value;
        let time = if self.still { FINAL } else { model_time(self.clock) };
        let rect = self.painter.card_rect();
        let (cx, cy) = ((rect.left + rect.right) as f32 / 2.0, (rect.top + rect.bottom) as f32 / 2.0);
        let (size, way) = if self.still { (1.0, 0.0) } else { (0.94 + 0.06 * here, (1.0 - here) * TRAVEL * self.scale * self.from) };
        let place = Matrix3x2 { M11: size, M12: 0.0, M21: 0.0, M22: size, M31: cx * (1.0 - size), M32: cy * (1.0 - size) + way };
        // SAFETY: calls on live objects of this window; the matrix is copied.
        unsafe {
            let back: ID3D11Texture2D = self.swap_chain.GetBuffer(0)?;
            self.painter.paint(&self.gpu, &back, self.size, Shot { time, still: self.still })?;
            self.visual.SetTransform2(&place)?;
            self.fade.SetOpacity2(unit(here * 1.25))?;
            self.composition.Commit()?;
            self.swap_chain.Present(interval, DXGI_PRESENT(0)).ok()
        }
    }

}

/// Shows one card from its beginning to its end.
pub fn show(kind: Kind, content: &Content, settings: &Settings, look: &Look) -> Result<()> {
    let mut card = CardWindow::new(kind, content, settings, look)?;
    let (mut frames, begun) = (0u32, Instant::now());
    let mut msg = MSG::default();
    loop {
        // SAFETY: `msg` outlives the calls.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    return Ok(());
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        match card.step()? {
            Next::Draw => frames += 1,
            Next::Sleep(until) => {
                let wait = until.map_or(u32::MAX, |t| t.saturating_duration_since(Instant::now()).as_millis() as u32 + 1);
                // SAFETY: waits for a message or the time, whichever comes first.
                if unsafe { MsgWaitForMultipleObjectsEx(None, wait, QS_ALLINPUT, MWMO_INPUTAVAILABLE) }.0 == u32::MAX {
                    return Err(Error::from_thread());
                }
            }
            Next::Gone => break,
        }
    }
    log::info!("a card was shown: {frames} frames in {:.1} s", begun.elapsed().as_secs_f32());
    Ok(())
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
