//! The icon beside the clock and its menu.

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::Shell::{NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_SETVERSION, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, HMENU, MF_GRAYED, MF_SEPARATOR, MF_STRING, PostMessageW, SetForegroundWindow, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    TrackPopupMenu, WM_NULL,
};
use windows::core::{HSTRING, PCWSTR, Result};

use crate::cards;
use crate::icon::Icon;
use crate::lang::Lang;

/// The icon, for as long as the program runs.
pub struct Tray {
    data: NOTIFYICONDATAW,
    _icon: Icon,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Demo,
    PauseHour,
    Pause,
    Resume,
    Settings,
    Quit,
}

impl Tray {
    /// What happens to the icon comes to `hwnd` as `message`.
    pub fn new(hwnd: HWND, message: u32) -> Result<Tray> {
        let icon = Icon::small()?;
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: message,
            hIcon: icon.0,
            ..Default::default()
        };
        for (to, from) in data.szTip.iter_mut().zip("RustyPop\0".encode_utf16()) {
            *to = from;
        }
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        let tray = Tray { data, _icon: icon };
        tray.add();
        Ok(tray)
    }

    /// Also after the taskbar was started again.
    pub fn add(&self) {
        // SAFETY: the structure says its own size and outlives the calls.
        unsafe {
            if Shell_NotifyIconW(NIM_ADD, &self.data).as_bool() {
                let _ = Shell_NotifyIconW(NIM_SETVERSION, &self.data);
            } else {
                // At sign-in the taskbar may not be there yet: it tells when it is.
                log::info!("there is no taskbar for the icon yet");
            }
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        // SAFETY: as in `add`.
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &self.data) };
    }
}

struct Menu(HMENU);

impl Drop for Menu {
    fn drop(&mut self) {
        // SAFETY: our own menu, closed by now.
        let _ = unsafe { DestroyMenu(self.0) };
    }
}

/// The menu's lines: `None` is a dividing line, a line without a command only says something.
fn lines(lang: Lang) -> Vec<Option<(Option<Command>, String)>> {
    let t = |en: &str, es: &str| if lang == Lang::Es { es.to_string() } else { en.to_string() };
    let mut out = vec![Some((Some(Command::Demo), t("See a demo", "Ver demo"))), None];
    match cards::paused() {
        Some(left) => {
            let says = match left {
                Some(d) => format!("{} {} min", t("Paused:", "En pausa:"), d.as_secs().div_ceil(60)),
                None => t("Paused", "En pausa"),
            };
            out.push(Some((None, says)));
            out.push(Some((Some(Command::Resume), t("Show cards again", "Volver a mostrar tarjetas"))));
        }
        None => {
            out.push(Some((Some(Command::PauseHour), t("Pause for 1 hour", "Pausar 1 hora"))));
            out.push(Some((Some(Command::Pause), t("Pause until I resume", "Pausar hasta que lo reanude"))));
        }
    }
    out.extend([None, Some((Some(Command::Settings), t("Settings", "Ajustes"))), Some((Some(Command::Quit), t("Quit RustyPop", "Salir de RustyPop")))]);
    out
}

/// Opens the menu at the mouse and waits for the choice.
pub fn menu(hwnd: HWND, lang: Lang) -> Option<Command> {
    let lines = lines(lang);
    // SAFETY: our own menu and window; every string outlives its call. The window has to be in front for the menu to close by a
    // click elsewhere, and the empty message afterwards is what Windows asks for.
    unsafe {
        let menu = Menu(CreatePopupMenu().ok()?);
        for (i, line) in lines.iter().enumerate() {
            let _ = match line {
                None => AppendMenuW(menu.0, MF_SEPARATOR, 0, PCWSTR::null()),
                Some((command, text)) => AppendMenuW(menu.0, if command.is_some() { MF_STRING } else { MF_STRING | MF_GRAYED }, i + 1, &HSTRING::from(text)),
            };
        }
        let mut at = POINT::default();
        GetCursorPos(&mut at).ok()?;
        let _ = SetForegroundWindow(hwnd);
        let chosen = TrackPopupMenu(menu.0, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, at.x, at.y, None, hwnd, None);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        lines.get((chosen.0 as usize).checked_sub(1)?)?.as_ref()?.0
    }
}
