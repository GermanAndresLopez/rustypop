//! What the mouse does to a card. The card's own window is larger than the card and lets every click through; a second window, exactly as
//! large as the card and as good as invisible, takes them.

use std::cell::RefCell;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{BLACK_BRUSH, CreateRoundRectRgn, GetStockObject, HBRUSH, SetWindowRgn};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

use super::place::Rect;
use super::window::Window;

const CLASS: PCWSTR = w!("RustyPop.CardInput");

/// Positions are pixels of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Move(i32, i32),
    Leave,
    Down(i32, i32),
    Up(i32, i32),
    /// Something else took the mouse away in the middle of a drag.
    Lost,
}

thread_local! {
    static EVENTS: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
}

/// What happened since the last time.
pub fn take() -> Vec<Event> {
    EVENTS.take()
}

extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: calls about our own window on its own thread; the structures outlive their calls.
    unsafe {
        let at = || {
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            (p.x, p.y)
        };
        let event = match msg {
            WM_MOUSEMOVE => {
                let mut ask = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut ask);
                let (x, y) = at();
                Event::Move(x, y)
            }
            WM_MOUSELEAVE => Event::Leave,
            WM_LBUTTONDOWN => {
                SetCapture(hwnd);
                let (x, y) = at();
                Event::Down(x, y)
            }
            WM_LBUTTONUP => {
                let (x, y) = at();
                // Told before the mouse is let go: "lost" then finds no drag to end.
                EVENTS.with_borrow_mut(|e| e.push(Event::Up(x, y)));
                let _ = ReleaseCapture();
                return LRESULT(0);
            }
            WM_CAPTURECHANGED => Event::Lost,
            // A click never takes the focus from the window the user works in.
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        };
        EVENTS.with_borrow_mut(|e| e.push(event));
        LRESULT(0)
    }
}

/// The window for a card at `r`, with corners of `radius`.
pub fn window(r: Rect, radius: i32) -> Result<Window> {
    EVENTS.take();
    // SAFETY: constant names, a procedure that lives as long as the program, and a stock brush. The window owns the region it is given.
    unsafe {
        let module = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: module,
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            ..Default::default()
        };
        RegisterClassW(&class);
        let ex = WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED;
        let window = Window(CreateWindowExW(ex, CLASS, w!("RustyPop"), WS_POPUP, r.x, r.y, r.w, r.h, None, None, Some(module), None)?);
        // The least that still takes clicks: one 255th.
        SetLayeredWindowAttributes(window.0, COLORREF(0), 1, LWA_ALPHA)?;
        SetWindowRgn(window.0, Some(CreateRoundRectRgn(0, 0, r.w + 1, r.h + 1, 2 * radius, 2 * radius)), false);
        let _ = ShowWindow(window.0, SW_SHOWNOACTIVATE);
        Ok(window)
    }
}
