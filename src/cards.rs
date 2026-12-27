//! From what the detector tells to the cards: which ones are shown, in which order, what they say and what a click does.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::Mutex;

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows::Win32::UI::Shell::{
    QUERY_USER_NOTIFICATION_STATE, QUNS_BUSY, QUNS_NOT_PRESENT, QUNS_PRESENTATION_MODE, QUNS_QUIET_TIME, QUNS_RUNNING_D3D_FULL_SCREEN,
    SHQueryUserNotificationState, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetClassNameW, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, SW_SHOWNORMAL, WINDOW_STYLE, WS_CAPTION, WS_MAXIMIZE,
    WS_POPUP, WS_THICKFRAME,
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::card::models::Kind;
use crate::card::window::{Ending, Showing, show};
use crate::card::{Content, Level};
use crate::config::{self, Settings};
use crate::devices::{Device, Event, LOW};
use crate::lang::Texts;
use crate::look::Look;
use crate::sound;

/// More arrivals than this at once share one card.
const MANY: usize = 3;

/// What has happened and has not been shown yet.
static WAITING: Mutex<VecDeque<Event>> = Mutex::new(VecDeque::new());

fn waiting() -> std::sync::MutexGuard<'static, VecDeque<Event>> {
    // A list of events is whole even if a thread died with it in its hands.
    WAITING.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn add(events: Vec<Event>) {
    waiting().extend(events);
}

/// The next card's events: one, or all arrivals when there are many.
fn next(queue: &mut VecDeque<Event>, settings: &Settings) -> Vec<Event> {
    queue.retain(|e| match e {
        Event::Arrived(_) => true,
        Event::Left(_) => settings.card_on_disconnect,
        Event::LowBattery(_) => settings.low_battery_alert,
        // It belongs to a card that is on the screen, or to none.
        Event::Updated(_) => false,
    });
    let arrived = |e: &Event| matches!(e, Event::Arrived(_));
    if queue.iter().filter(|e| arrived(e)).count() > MANY {
        let (many, rest) = queue.drain(..).partition(arrived);
        *queue = rest;
        return Vec::from(many);
    }
    queue.pop_front().into_iter().collect()
}

/// What a card says about a device.
fn content(event: &Event, name: Option<&str>, texts: &Texts) -> Content {
    let (Event::Arrived(d) | Event::Updated(d) | Event::Left(d) | Event::LowBattery(d)) = event;
    let leaving = matches!(event, Event::Left(_));
    let own = name.or(d.volume.as_ref().map(|v| v.label.as_str()).filter(|l| !l.is_empty())).or(d.name.as_deref()).unwrap_or(texts.name(d.kind));
    let title = match &d.volume {
        Some(v) if !leaving => format!("{own} ({})", v.root.trim_end_matches('\\')),
        _ => own.to_string(),
    };
    let low = d.battery.is_some_and(|b| b <= LOW);
    let level = match (&d.volume, d.battery) {
        _ if leaving => None,
        (Some(v), _) if v.size > 0 => {
            let used = 1.0 - v.free as f32 / v.size as f32;
            Some(Level { text: format!("{} {}", amount(v.free), texts.free), filled: used, low: used > 0.95 })
        }
        (_, Some(b)) => Some(Level { text: format!("{b} %"), filled: b as f32 / 100.0, low }),
        _ => None,
    };
    let state = match () {
        _ if leaving => texts.disconnected,
        _ if low => texts.low_battery,
        _ if d.volume.is_some() => texts.ready,
        _ => texts.connected,
    };
    Content { title, state: state.into(), level }
}

/// A size as Windows writes it, without decimals from ten on.
fn amount(bytes: u64) -> String {
    let (mut v, mut unit) = (bytes as f64, 0);
    while v >= 1000.0 && unit < 4 {
        v /= 1024.0;
        unit += 1;
    }
    let name = ["B", "KB", "MB", "GB", "TB"][unit];
    if v < 9.95 && unit > 1 { format!("{v:.1} {name}") } else { format!("{v:.0} {name}") }
}

/// Shows all that waits, one card after the other.
pub fn show_waiting(file: Option<&Path>, look: &dyn Fn() -> (Look, &'static Texts)) {
    loop {
        // Read each time: it is small, and cards are rare.
        let settings = file.map_or_else(Settings::default, |f| config::load(f).settings);
        let events = next(&mut waiting(), &settings);
        let Some(event) = events.first() else { return };
        if busy() {
            // What was missed is not shown later.
            waiting().clear();
            log::info!("no card: the screen is taken");
            return;
        }
        let (look, texts) = look();
        let (Event::Arrived(d) | Event::Updated(d) | Event::Left(d) | Event::LowBattery(d)) = event;
        let choice = settings.devices.get(&d.key);
        let own_name = choice.and_then(|c| c.name.as_deref()).filter(|n| !n.trim().is_empty());
        let many = events.len() > 1;
        let kind = if many { Kind::Generic } else { choice.and_then(|c| c.kind.as_deref()).and_then(Kind::named).unwrap_or(d.kind) };
        let chosen = settings.chosen(kind.id(), (!many).then_some(d.key.as_str()));
        let said = if many { group(&events, &settings, texts) } else { content(event, own_name, texts) };
        let update = || {
            let mut queue = waiting();
            let at = queue.iter().rposition(|e| matches!(e, Event::Updated(new) if new.key == d.key))?;
            queue.remove(at).filter(|_| !many).map(|e| content(&e, own_name, texts))
        };
        let leaving = matches!(event, Event::Left(_));
        if settings.sound {
            drop(sound::play(if leaving { chosen.sound_out } else { chosen.sound_in }, kind, leaving, settings.volume));
        }
        let showing = Showing { kind, model_style: chosen.model_style, content: &said, update: &update, settings: &settings, look: &look, placing: false };
        match show(&showing) {
            Ok(Ending::Quit) => return,
            Ok(Ending::Clicked) if !leaving => open(d),
            Ok(_) => {}
            Err(e) => log::error!("a card cannot be shown: {e}"),
        }
    }
}

fn group(events: &[Event], settings: &Settings, texts: &Texts) -> Content {
    let names: Vec<String> = events
        .iter()
        .filter_map(|e| match e {
            Event::Arrived(d) => Some(settings.devices.get(&d.key).and_then(|c| c.name.clone()).or(d.name.clone()).unwrap_or(texts.name(d.kind).into())),
            _ => None,
        })
        .collect();
    Content { title: format!("{} {}", names.len(), texts.devices), state: names.join(", "), level: None }
}

/// The drive, or Windows' page for such devices.
fn open(d: &Device) {
    let what = match &d.volume {
        Some(v) => HSTRING::from(&v.root),
        None if d.bluetooth => HSTRING::from("ms-settings:bluetooth"),
        None => HSTRING::from("ms-settings:connecteddevices"),
    };
    // SAFETY: the strings are terminated and outlive the call.
    let r = unsafe { ShellExecuteW(None, w!("open"), &what, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    if r.0 as usize <= 32 {
        log::warn!("the click could not open anything ({})", r.0 as usize);
    }
}

/// A game, a film, a presentation, "do not disturb" or a locked screen: no moment for a card.
fn busy() -> bool {
    // SAFETY: only questions about the session and the window in front.
    unsafe {
        SHQueryUserNotificationState().is_ok_and(is_taken) || covers_screen(GetForegroundWindow())
    }
}

/// Only the answers that clearly say so: Windows 10 also gives a 0 that is documented nowhere while nothing is going on, and "an app is
/// running" is a store app that need not cover anything.
fn is_taken(state: QUERY_USER_NOTIFICATION_STATE) -> bool {
    [QUNS_NOT_PRESENT, QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN, QUNS_PRESENTATION_MODE, QUNS_QUIET_TIME].contains(&state)
}

/// An ordinary window, by its style. A maximised one covers the whole screen too when the taskbar hides itself, and may paint its own
/// title; some games keep the bits of a title without having one.
fn is_ordinary(style: u32) -> bool {
    let has = |bits: WINDOW_STYLE| style & bits.0 == bits.0;
    let borderless = has(WS_POPUP) && !has(WS_THICKFRAME);
    has(WS_MAXIMIZE | WS_THICKFRAME) || has(WS_CAPTION) && !borderless
}

/// Whether a window without a title covers its whole monitor and is not the desktop.
fn covers_screen(hwnd: HWND) -> bool {
    if hwnd.is_invalid() {
        return false;
    }
    let (mut r, mut class) = (RECT::default(), [0u16; 64]);
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: a window that went away meanwhile makes the calls fail; the structures outlive them.
    unsafe {
        let len = GetClassNameW(hwnd, &mut class) as usize;
        let class = String::from_utf16_lossy(&class[..len.min(64)]);
        if ["Progman", "WorkerW", "Shell_TrayWnd", "Windows.UI.Core.CoreWindow", "XamlExplorerHostIslandWindow"].contains(&class.as_str())
            || is_ordinary(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32)
            || GetWindowRect(hwnd, &mut r).is_err()
            || !GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info).as_bool()
        {
            return false;
        }
    }
    let m = info.rcMonitor;
    r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::Volume;
    use crate::lang::Lang;

    fn device(key: &str) -> Device {
        Device { key: key.into(), kind: Kind::Mouse, ..Device::default() }
    }

    #[test]
    fn cards_come_one_by_one_and_many_share_one() {
        let s = Settings::default();
        let mut q: VecDeque<Event> = ["a", "b"].map(|k| Event::Arrived(device(k))).into();
        q.push_back(Event::Left(device("c")));
        assert_eq!(next(&mut q, &s), [Event::Arrived(device("a"))]);
        assert_eq!(next(&mut q, &s), [Event::Arrived(device("b"))]);
        assert_eq!(next(&mut q, &s), [], "no card on leaving unless it is wanted");
        let mut q: VecDeque<Event> = ["a", "b", "c", "d"].map(|k| Event::Arrived(device(k))).into();
        q.push_front(Event::LowBattery(device("e")));
        assert_eq!(next(&mut q, &s).len(), 4);
        assert_eq!(next(&mut q, &s), [Event::LowBattery(device("e"))]);
    }

    #[test]
    fn only_a_taken_screen_holds_cards_back() {
        // 0 is what this Windows 10 says with a terminal in front; 5 and 7 are "all is well" and "an app".
        assert_eq!([0, 1, 2, 3, 4, 5, 6, 7].map(|s| is_taken(QUERY_USER_NOTIFICATION_STATE(s))), [false, true, true, true, true, false, true, false]);
        assert!(is_ordinary(0x15CF_0000), "a maximised terminal");
        assert!(is_ordinary((WS_MAXIMIZE | WS_THICKFRAME | WS_POPUP).0) && !is_ordinary(WS_POPUP.0) && !is_ordinary((WS_POPUP | WS_CAPTION).0));
    }

    #[test]
    fn a_battery_is_shown_only_when_there_is_one() {
        let t = Lang::Es.texts();
        let none = content(&Event::Arrived(device("a")), None, t);
        assert_eq!((none.title.as_str(), none.state.as_str(), none.level), ("Ratón", "Conectado", None));
        let low = content(&Event::Arrived(Device { battery: Some(20), name: Some("M1".into()), ..device("a") }), Some("Mío"), t);
        assert_eq!((low.title.as_str(), low.state.as_str()), ("Mío", "Batería baja"));
        assert!(low.level.is_some_and(|l| l.low && l.text == "20 %"));
    }

    #[test]
    fn a_drive_says_its_letter_and_its_room() {
        let v = Volume { root: "E:\\".into(), label: "FOTOS".into(), size: 64 << 30, free: 40 << 30 };
        let d = Device { kind: Kind::Usb, volume: Some(v), ..device("a") };
        let c = content(&Event::Arrived(d.clone()), None, Lang::Es.texts());
        assert_eq!((c.title.as_str(), c.state.as_str()), ("FOTOS (E:)", "Lista para usar"));
        assert!(c.level.is_some_and(|l| l.text == "40 GB libres" && (l.filled - 0.375).abs() < 1e-3));
        assert_eq!(content(&Event::Left(d), None, Lang::Es.texts()).title, "FOTOS");
        assert_eq!([500, 1536 << 20, 3 << 40].map(amount), ["500 B", "1.5 GB", "3.0 TB"]);
    }
}
