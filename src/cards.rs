//! From what the detector tells to the cards: which ones are shown, in which order, what they say and what a click does.

use std::cell::Cell;
use std::collections::VecDeque;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows::Win32::UI::Shell::{
    QUERY_USER_NOTIFICATION_STATE, QUNS_BUSY, QUNS_NOT_PRESENT, QUNS_PRESENTATION_MODE, QUNS_QUIET_TIME, QUNS_RUNNING_D3D_FULL_SCREEN,
    SHQueryUserNotificationState,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetClassNameW, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, WINDOW_STYLE, WS_CAPTION, WS_MAXIMIZE,
    WS_POPUP, WS_THICKFRAME,
};

use crate::card::models::Kind;
use crate::card::window::{Ending, News};
use crate::card::{Content, Level};
use crate::child::{Order, Stage};
use crate::config::{self, Notify, Settings};
use crate::devices::{self, Device, Event, LOW};
use crate::lang::Lang;
use crate::look::Look;

/// More arrivals than this at once share one card.
const MANY: usize = 3;

/// `None`: no pause; `Some(None)`: until the user ends it.
static PAUSE: Mutex<Option<Option<Instant>>> = Mutex::new(None);

pub fn pause(pause: Option<Option<Duration>>) {
    *PAUSE.lock().unwrap_or_else(|e| e.into_inner()) = pause.map(|p| p.map(|d| Instant::now() + d));
}

/// The pause that holds now, and how much of it is left.
pub fn paused() -> Option<Option<Duration>> {
    match *PAUSE.lock().unwrap_or_else(|e| e.into_inner()) {
        Some(Some(until)) => until.checked_duration_since(Instant::now()).map(Some),
        Some(None) => Some(None),
        None => None,
    }
}

/// What has happened and has not been shown yet.
static WAITING: Mutex<VecDeque<Event>> = Mutex::new(VecDeque::new());

fn waiting() -> std::sync::MutexGuard<'static, VecDeque<Event>> {
    // A list of events is whole even if a thread died with it in its hands.
    WAITING.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn add(events: Vec<Event>) {
    let mut queue = waiting();
    for e in events {
        enqueue(&mut queue, e);
    }
}

/// Of a device that comes and goes faster than it can be shown, only the last coming and the last going wait.
fn enqueue(queue: &mut VecDeque<Event>, event: Event) {
    if let Event::Arrived(new) | Event::Left(new) = &event {
        let same = |e: &Event| matches!(e, Event::Arrived(d) | Event::Left(d) if d.key == new.key);
        if queue.iter().filter(|e| same(e)).count() > 1
            && let Some(first) = queue.iter().position(same)
        {
            queue.remove(first);
        }
    }
    queue.push_back(event);
}

/// What it is, for the user or for us.
fn kind_of(d: &Device, settings: &Settings) -> Kind {
    settings.devices.get(&d.key).and_then(|c| c.kind.as_deref()).and_then(Kind::named).unwrap_or(d.kind)
}

/// Whether the settings want a card for it.
fn is_wanted(event: &Event, settings: &Settings) -> bool {
    let shown = |d: &Device| settings.chosen(kind_of(d, settings).id(), Some(&d.key)).show;
    match event {
        Event::Arrived(d) => shown(d),
        Event::Left(d) => settings.tells_leaving() && shown(d),
        Event::LowBattery(d) => settings.low_battery_alert && shown(d),
        // It belongs to a card that is on the screen, or to none.
        Event::Updated(_) => false,
    }
}

/// The next card's events: one, or all arrivals when there are many.
fn next(queue: &mut VecDeque<Event>, settings: &Settings) -> Vec<Event> {
    queue.retain(|e| {
        let wanted = is_wanted(e, settings);
        if let (Event::Arrived(d), false) = (e, wanted) {
            log::info!("not told: {} is switched off in the settings", kind_of(d, settings).id());
        }
        wanted
    });
    let arrived = |e: &Event| matches!(e, Event::Arrived(_));
    if queue.iter().filter(|e| arrived(e)).count() > MANY {
        let (many, rest) = queue.drain(..).partition(arrived);
        *queue = rest;
        return Vec::from(many);
    }
    queue.pop_front().into_iter().collect()
}

/// What the card of a device that arrives would say.
pub fn arrival(d: &Device, name: Option<&str>, lang: Lang) -> Content {
    content(&Event::Arrived(d.clone()), name, lang)
}

/// What a card says about a device.
fn content(event: &Event, name: Option<&str>, lang: Lang) -> Content {
    let (Event::Arrived(d) | Event::Updated(d) | Event::Left(d) | Event::LowBattery(d)) = event;
    let leaving = matches!(event, Event::Left(_));
    let own = name.or(d.volume.as_ref().map(|v| v.label.as_str()).filter(|l| !l.is_empty())).or(d.name.as_deref()).unwrap_or(lang.kind(d.kind));
    let title = match &d.volume {
        Some(v) if !leaving => format!("{own} ({})", v.root.trim_end_matches('\\')),
        _ => own.to_string(),
    };
    let low = d.battery.is_some_and(|b| b <= LOW);
    let level = match (&d.volume, d.battery) {
        _ if leaving => None,
        (Some(v), _) if v.size > 0 => {
            let used = 1.0 - v.free as f32 / v.size as f32;
            Some(Level { text: format!("{} {}", amount(v.free), lang.t("free")), filled: used, low: used > 0.95 })
        }
        (_, Some(b)) => Some(Level { text: format!("{b} %"), filled: b as f32 / 100.0, low }),
        _ => None,
    };
    let state = match () {
        _ if leaving => lang.t("Disconnected"),
        _ if low => lang.t("Low battery"),
        _ if d.volume.is_some() => lang.t("Ready to use"),
        _ => lang.t("Connected"),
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
pub fn show_waiting(stage: &mut Stage, file: Option<&Path>, look: &dyn Fn() -> (Look, Lang)) {
    while !waiting().is_empty() {
        // Read each time: it is small, and cards are rare.
        let settings = file.map_or_else(Settings::default, |f| config::load(f).settings);
        let events = next(&mut waiting(), &settings);
        let Some(event) = events.first() else { return };
        if paused().is_some() || busy() {
            // What was missed is not shown later.
            waiting().clear();
            log::info!("no card: paused, or the screen is taken");
            return;
        }
        let (look, lang) = look();
        let (Event::Arrived(d) | Event::Updated(d) | Event::Left(d) | Event::LowBattery(d)) = event;
        let choice = settings.devices.get(&d.key);
        let own_name = choice.and_then(|c| c.name.clone()).filter(|n| !n.trim().is_empty());
        let own_name = own_name.as_deref();
        let many = events.len() > 1;
        let kind = if many { Kind::Generic } else { kind_of(d, &settings) };
        let chosen = settings.chosen(kind.id(), (!many).then_some(d.key.as_str()));
        let said = if many { group(&events, &settings, lang) } else { content(event, own_name, lang) };
        let leaving = matches!(event, Event::Left(_));
        let order = Order {
            kind,
            model_style: chosen.model_style,
            tone: chosen.tone,
            content: said,
            sound: settings.sound.then_some(if leaving { chosen.sound_out } else { chosen.sound_in }),
            settings,
            look,
            placing: false,
            leaving,
            opens: (!leaving).then(|| opens(d)),
        };
        let sent_away = Cell::new(false);
        let update = || {
            let mut queue = waiting();
            if let Some(at) = queue.iter().rposition(|e| matches!(e, Event::Updated(new) if new.key == d.key)) {
                return queue.remove(at).filter(|_| !many).map(|e| News::Say(content(&e, own_name, lang)));
            }
            let make_room = order.settings.notify == Notify::Windows && !sent_away.get() && queue.iter().any(|e| is_wanted(e, &order.settings));
            make_room.then(|| {
                sent_away.set(true);
                News::Leave
            })
        };
        match stage.show(&order, &update) {
            Ok(Ending::Quit) => return,
            Ok(_) => {}
            Err(e) => log::error!("a card cannot be shown: {e}"),
        }
    }
}

/// A card without a device, to see how it looks: what is chosen for `kind`, or for the device `key`.
pub fn show_demo(stage: &mut Stage, kind: Kind, key: Option<&str>, file: Option<&Path>, look: &Look, lang: Lang) {
    log::info!("a demo was asked for");
    let settings = file.map_or_else(Settings::default, |f| config::load(f).settings);
    let chosen = settings.chosen(kind.id(), key);
    let own_name = key.and_then(|k| settings.devices.get(k)).and_then(|c| c.name.clone());
    // A real device says only what is known about it.
    let said = match key {
        Some(k) => {
            let d = devices::seen().into_iter().find(|s| s.device.key == k).map(|s| s.device);
            arrival(&d.unwrap_or(Device { kind, ..Device::default() }), own_name.as_deref(), lang)
        }
        None => example(kind, lang, false),
    };
    let order = Order {
        kind,
        model_style: chosen.model_style,
        tone: chosen.tone,
        content: said,
        sound: settings.sound.then_some(chosen.sound_in),
        settings,
        look: look.clone(),
        placing: false,
        leaving: false,
        opens: None,
    };
    if let Err(e) = stage.show(&order, &|| None) {
        log::error!("a card cannot be shown: {e}");
    }
}

/// The card the user drags to where cards shall appear. The place is saved.
pub fn place(stage: &mut Stage, file: &Path, look: &Look, lang: Lang) -> Result<(), String> {
    let content = Content { title: lang.t("Drag me anywhere").into(), state: lang.t("Notifications will appear here").into(), level: None };
    let settings = config::load(file).settings;
    let order = Order { kind: Kind::Generic, model_style: settings.model_style, tone: None, content, settings, look: look.clone(), placing: true, sound: None, leaving: false, opens: None };
    if let Ending::Placed(at) = stage.show(&order, &|| None)? {
        // Read again: they may have been changed while the card was on the screen.
        let mut now = config::load(file).settings;
        (now.position, now.own_position) = (config::Position::Custom, at);
        now.save(file).map_err(|e| format!("the place cannot be saved: {e}"))?;
    }
    Ok(())
}

/// What a demo card says: made-up values, never shown for a real device.
pub fn example(kind: Kind, lang: Lang, leaving: bool) -> Content {
    let drive = matches!(kind, Kind::Usb | Kind::Ssd | Kind::Sd);
    let level = match kind {
        Kind::Usb => Some(Level { text: format!("40 GB {}", lang.t("free")), filled: 0.38, low: false }),
        Kind::Ssd => Some(Level { text: format!("612 GB {}", lang.t("free")), filled: 0.39, low: false }),
        Kind::Sd => Some(Level { text: format!("51 GB {}", lang.t("free")), filled: 0.2, low: false }),
        Kind::Wired | Kind::Microphone | Kind::Wheel | Kind::Drawing | Kind::Webcam | Kind::Monitor | Kind::Printer | Kind::Scanner | Kind::Generic => None,
        Kind::Mouse => Some(Level { text: "14 %".into(), filled: 0.14, low: true }),
        _ => Some(Level { text: "82 %".into(), filled: 0.82, low: false }),
    };
    Content {
        title: lang.kind(kind).into(),
        state: if leaving { lang.t("Disconnected") } else if drive { lang.t("Ready to use") } else { lang.t("Connected") }.into(),
        level: level.filter(|_| !leaving),
    }
}

fn group(events: &[Event], settings: &Settings, lang: Lang) -> Content {
    let names: Vec<String> = events
        .iter()
        .filter_map(|e| match e {
            Event::Arrived(d) => Some(settings.devices.get(&d.key).and_then(|c| c.name.clone()).or(d.name.clone()).unwrap_or(lang.kind(d.kind).into())),
            _ => None,
        })
        .collect();
    Content { title: format!("{} {}", names.len(), lang.t("devices connected")), state: names.join(", "), level: None }
}

/// What a click on its card opens: the drive, or Windows' page for such devices.
fn opens(d: &Device) -> String {
    match &d.volume {
        Some(v) => v.root.clone(),
        None if d.bluetooth => "ms-settings:bluetooth".into(),
        None if d.kind == Kind::Wired => "ms-settings:sound".into(),
        None => "ms-settings:connecteddevices".into(),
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
    fn who_comes_and_goes_all_the_time_does_not_fill_the_queue() {
        let mut q = VecDeque::from([Event::Arrived(device("b"))]);
        for _ in 0..9 {
            enqueue(&mut q, Event::Left(device("a")));
            enqueue(&mut q, Event::Arrived(device("a")));
        }
        assert_eq!(q, [Event::Arrived(device("b")), Event::Left(device("a")), Event::Arrived(device("a"))]);
        let always = Settings { notify: Notify::Always, ..Settings::default() };
        next(&mut q, &always);
        assert_eq!(next(&mut q, &always), [Event::Left(device("a"))], "always means leaving too");
    }

    #[test]
    fn a_kind_that_is_switched_off_gets_no_card() {
        let s = Settings::parse(br#"{ "kinds": { "mouse": { "show": false } }, "devices": { "b": { "kind": "pen" } } }"#).unwrap();
        let mut q: VecDeque<Event> = ["a", "b"].map(|k| Event::Arrived(device(k))).into();
        assert_eq!(next(&mut q, &s), [Event::Arrived(device("b"))]);
    }

    #[test]
    fn a_pause_ends_by_itself() {
        pause(Some(Some(Duration::from_secs(60))));
        assert!(paused().is_some_and(|p| p.is_some()));
        pause(Some(Some(Duration::ZERO)));
        std::thread::sleep(Duration::from_millis(2));
        assert!(paused().is_none());
        pause(Some(None));
        assert_eq!(paused(), Some(None));
        pause(None);
        assert!(paused().is_none());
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
        let t = Lang::named("es").unwrap();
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
        let c = content(&Event::Arrived(d.clone()), None, Lang::named("es").unwrap());
        assert_eq!((c.title.as_str(), c.state.as_str()), ("FOTOS (E:)", "Lista para usar"));
        assert!(c.level.is_some_and(|l| l.text == "40 GB libres" && (l.filled - 0.375).abs() < 1e-3));
        assert_eq!(content(&Event::Left(d), None, Lang::named("es").unwrap()).title, "FOTOS");
        assert_eq!([500, 1536 << 20, 3 << 40].map(amount), ["500 B", "1.5 GB", "3.0 TB"]);
    }
}
