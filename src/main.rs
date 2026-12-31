//! RustyPop: animated 3D cards for devices that connect. An add-on for rustyfiles.
#![windows_subsystem = "windows"]

mod args;
mod autostart;
mod card;
mod cards;
mod child;
#[cfg(debug_assertions)]
mod film;
mod config;
mod devices;
mod icon;
mod instance;
mod lang;
mod logging;
mod look;
mod paths;
mod registry;
mod settings;
mod sound;
mod tray;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::Shell::NIN_SELECT;
use windows::Win32::UI::WindowsAndMessaging::{
    PBT_APMSUSPEND, RegisterWindowMessageW, WM_CONTEXTMENU,
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, MSG, PostMessageW, PostQuitMessage, RegisterClassW, TranslateMessage,
    DBT_DEVICEARRIVAL, DBT_DEVICEREMOVECOMPLETE, PBT_APMRESUMEAUTOMATIC, WM_APP, WM_CLOSE, WM_DEVICECHANGE, WM_DESTROY, WM_POWERBROADCAST, WM_SETTINGCHANGE, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::w;

use card::models::Kind;
use card::painter::Card;
use card::window::Showing;
use card::{Layout, Skin};
use lang::Lang;
use look::{Look, Read};

/// `look.json` may have changed.
const WM_LOOK_CHANGED: u32 = WM_APP + 2;
/// The detector has something to show.
const WM_DEVICES: u32 = WM_APP + 3;
/// The icon beside the clock was used.
const WM_TRAY: u32 = WM_APP + 4;
/// The icon was chosen with the keyboard; the crate leaves this one out.
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
/// The settings window asks for something.
const WM_ASKED: u32 = WM_APP + 5;
/// rustyfiles may have installed a newer version.
const WM_UPDATED: u32 = WM_APP + 6;

/// The message by which a new taskbar makes itself known.
static TASKBAR: AtomicU32 = AtomicU32::new(0);

/// What the main thread knows.
struct App {
    look: Look,
    look_path: Option<PathBuf>,
    /// The `--theme` argument, for when there is no `look.json`.
    theme: Option<String>,
    /// The `--lang` argument.
    lang: Option<String>,
    settings: Option<PathBuf>,
    detector: Option<devices::Detector>,
    tray: Option<tray::Tray>,
    /// The settings, also when they were closed.
    panel: Option<child::Panel>,
    /// What the tray's demo shows next.
    demo: usize,
    /// The language chosen in the settings.
    chosen_lang: Option<String>,
    /// The newer version that was started to take over: one writing of a file is told more than once.
    newer: Option<PathBuf>,
}

impl App {
    fn lang(&self) -> Lang {
        Lang::choose(self.chosen_lang.as_deref(), self.look.language.as_deref(), self.lang.as_deref())
    }

    /// Another language was chosen in the settings, which have saved it.
    fn refresh_language(&mut self) {
        self.chosen_lang = self.settings.as_deref().and_then(|f| config::load(f).settings.language);
        let lang = self.lang();
        if let Some(p) = &mut self.panel {
            p.look_changed(&self.look, lang);
        }
    }

    /// Tells the detector what the settings say about which comings and goings are told.
    fn refresh_nap(&self) {
        if let Some(s) = self.settings.as_deref().map(|f| config::load(f).settings) {
            devices::set_notify(s.notify, s.nap_minutes);
        }
    }

    /// Shows the icon beside the clock or takes it away, as the settings say.
    fn refresh_tray(&mut self, hwnd: HWND) {
        let wanted = self.settings.as_deref().is_none_or(|f| config::load(f).settings.tray_icon);
        if !wanted {
            self.tray = None;
            // Without the menu nobody could end a pause.
            cards::pause(None);
        } else if self.tray.is_none() {
            match tray::Tray::new(hwnd, WM_TRAY) {
                Ok(t) => self.tray = Some(t),
                Err(e) => log::error!("there is no icon beside the clock: {e}"),
            }
        }
    }

    /// After an update in rustyfiles the new version takes over: it is started, and it ends this one.
    fn give_way(&mut self) {
        let Some(newer) = instance::newer_installed().filter(|n| self.newer.as_ref() != Some(n)) else { return };
        let named = [("--theme", &self.theme), ("--lang", &self.lang)];
        let args = named.into_iter().filter_map(|(name, value)| Some([name.into(), value.as_ref()?.into()])).flatten();
        match instance::start_newer(&newer, std::iter::once("--startup".into()).chain(args)) {
            Ok(()) => {
                log::info!("rustyfiles installed a newer version: it takes over");
                self.newer = Some(newer);
            }
            Err(e) => log::warn!("the newer version cannot be started: {e}"),
        }
    }

    /// Reads the look again. A file that makes no sense changes nothing.
    fn refresh_look(&mut self) {
        let new = match look::read(self.look_path.as_deref()) {
            Read::Look(l) => l,
            Read::Missing => Look::of_windows(self.theme.as_deref()),
            Read::Invalid => return log::warn!("look.json is not valid; the look stays as it was"),
        };
        if new != self.look {
            // While a colour is being dragged in rustyfiles it changes many times in a second.
            if (new.theme, new.material) != (self.look.theme, self.look.material) {
                log::info!("the look changed: {:?}, {:?}", new.theme, new.material);
            }
            self.look = new;
            let lang = self.lang();
            if let Some(p) = &mut self.panel {
                p.look_changed(&self.look, lang);
            }
        }
    }
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn main() -> ExitCode {
    let args = args::parse(std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()));
    let data = paths::data_dir();
    if let Some(dir) = &data {
        logging::start(dir, args.card || args.panel);
    }
    if args.uninstall {
        return uninstall();
    }
    // SAFETY: called before the first window is made. It fails on a Windows without it, which then scales our windows itself.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    if args.card {
        return child::card();
    }
    if args.panel {
        return child::panel();
    }
    #[cfg(debug_assertions)]
    if let Some(folder) = &args.film {
        return film::make(folder.as_ref());
    }
    if args.demo.is_some() || args.render.is_some() || args.place || args.list_devices {
        return tools(&args);
    }
    // The startup entry can still name an older version than the one installed.
    if let Some(newer) = instance::newer_installed() {
        match instance::start_newer(&newer, std::env::args_os().skip(1)) {
            Ok(()) => return ExitCode::SUCCESS,
            Err(e) => log::warn!("the newer version cannot be started: {e}"),
        }
    }
    let mut lock = instance::lock();
    if matches!(lock, Ok(None)) && instance::end_older() {
        log::info!("an older version was running and was ended");
        lock = instance::lock();
    }
    let _lock = match lock {
        Ok(Some(lock)) => lock,
        Ok(None) => {
            if !args.startup && !instance::ask_for_settings() {
                log::warn!("the running instance does not answer");
            }
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            log::error!("the instance lock cannot be made: {e}");
            return ExitCode::FAILURE;
        }
    };
    log::info!("RustyPop {} starts (language: {})", env!("CARGO_PKG_VERSION"), args.lang.as_deref().unwrap_or("not given"));

    let settings = data.map(|d| d.join("settings.json"));
    let (mut chosen_lang, mut news) = (None, false);
    if let Some(path) = &settings {
        let loaded = config::load(path);
        chosen_lang.clone_from(&loaded.settings.language);
        news = loaded.settings.has_news();
        if loaded.first_run && let Err(e) = loaded.settings.save(path) {
            log::warn!("settings cannot be saved: {e}");
        }
    }

    let look_path = look::path(std::env::var_os("RUSTYFILES_LOOK").map(PathBuf::from), std::env::current_exe().ok().as_deref());
    let mut app = App { look: Look::of_windows(args.theme.as_deref()), look_path: look_path.clone(), theme: args.theme, lang: args.lang, settings, detector: None, tray: None, panel: None, demo: 0, chosen_lang, newer: None };
    app.refresh_look();
    APP.set(Some(app));

    autostart::follow(autostart::name());
    // After an update the settings open once by themselves, to say what is new.
    match run(look_path, !args.startup || news) {
        Ok(()) => {
            log::info!("RustyPop ends");
            ExitCode::SUCCESS
        }
        Err(e) => {
            log::error!("RustyPop cannot run: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `--demo`, `--render` and `--place`: a card without a device. They run beside a RustyPop that is already there.
fn tools(args: &args::Args) -> ExitCode {
    // SAFETY: lets the messages below reach the console we were started from; without one there is nobody to read them.
    let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    match try_tools(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            log::error!("{e}");
            eprintln!("rustypop: {e}");
            ExitCode::FAILURE
        }
    }
}

fn try_tools(args: &args::Args) -> Result<(), String> {
    if args.list_devices {
        print!("{}", devices::list());
        return Ok(());
    }
    fn choice<T: serde::de::DeserializeOwned>(name: &str, value: &Option<String>, or: T) -> Result<T, String> {
        let Some(v) = value else { return Ok(or) };
        serde_json::from_value(v.as_str().into()).map_err(|_| format!("{name}: \"{v}\" is not known"))
    }
    let number = |name: &str, value: &Option<String>, or: f32, most: f32| match value {
        None => Ok(or),
        Some(v) => v.parse::<f32>().ok().filter(|n| (0.0..=most).contains(n)).ok_or_else(|| format!("{name}: \"{v}\" is not a number from 0 to {most}")),
    };
    if args.render.as_deref() == Some("settings") {
        let out = args.out.as_ref().ok_or("--render needs --out <file.png>")?;
        let (page, open) = args.page.as_deref().map_or(("card", false), |p| p.strip_suffix("+").map_or((p, false), |p| (p, true)));
        let news = page == "news";
        let page = settings::Page::named(if news { "card" } else { page }).ok_or("--page: news, card, place, sounds, notices, devices, kinds, general or help, with a + for what is behind it")?;
        let mut look = Look::of_windows(args.theme.as_deref());
        if args.theme.is_none() && let Read::Look(l) = look::read(std::env::var_os("RUSTYFILES_LOOK").map(PathBuf::from).as_deref()) {
            look = l;
        }
        let lang = Lang::choose(None, args.lang.as_deref().or(look.language.as_deref()), None);
        let start = settings::Start { file: None, look, lang };
        let (scale, scroll) = (number("--scale", &args.scale, 1.0, 4.0)?.max(0.5), number("--time", &args.time, 0.0, 9000.0)?);
        let size = match args.size.as_deref() {
            Some(s) => s.split_once('x').and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?])).filter(|s: &[f32; 2]| s.iter().all(|v| (200.0..=4000.0).contains(v))).ok_or("--size: for example 1500x800")?,
            None => settings::SIZE,
        };
        return settings::picture(page, open, start, config::Settings { welcomed: args.page.is_some(), news: if news { "" } else { config::NEWS }.into(), ..config::Settings::default() }, (size, scale, scroll), out.as_ref()).map_err(|e| format!("the picture cannot be made: {e}"));
    }
    let kind = match args.render.as_ref().or(args.demo.as_ref()) {
        Some(id) => Kind::named(id).ok_or_else(|| format!("\"{id}\" is not a model; there are: {}", Kind::ALL.iter().map(|k| k.id()).collect::<Vec<_>>().join(", ")))?,
        None => Kind::Generic,
    };

    let file = paths::data_dir().map(|d| d.join("settings.json"));
    let mut settings = file.as_deref().map_or_else(config::Settings::default, |f| config::load(f).settings);
    settings.card_style = choice("--style", &args.style, settings.card_style)?;
    settings.card_size = choice("--size", &args.size, settings.card_size)?;
    settings.position = choice("--position", &args.position, settings.position)?;
    let chosen = settings.chosen(kind.id(), None);
    let model_style = choice("--model", &args.model, chosen.model_style)?;
    let sound = choice("--sound", &args.sound, if args.leaving { chosen.sound_out } else { chosen.sound_in })?;
    let mut look = Look::of_windows(args.theme.as_deref());
    if args.theme.is_none()
        && let Read::Look(l) = look::read(std::env::var_os("RUSTYFILES_LOOK").map(PathBuf::from).as_deref())
    {
        look = l;
    }
    let lang = Lang::choose(settings.language.as_deref().filter(|_| args.lang.is_none()), args.lang.as_deref().or(look.language.as_deref()), None);
    if args.place {
        return cards::place(&mut child::Stage::default(), &file.ok_or("there is no data folder")?, &look, lang);
    }
    let content = cards::example(kind, lang, args.leaving);
    if args.render.is_none() {
        let playing = settings.sound.then(|| sound::play(sound, kind, args.leaving, settings.volume)).flatten();
        let showing = Showing { kind, model_style, tone: chosen.tone, content: &content, update: &|| None, settings: &settings, look: &look, placing: false };
        card::window::show(&showing).map_err(|e| format!("the card cannot be shown: {e}"))?;
        if let Some(thread) = playing {
            let _ = thread.join();
        }
        return Ok(());
    }
    let out = args.out.as_ref().ok_or("--render needs --out <file.png>")?;
    let scale = number("--scale", &args.scale, 1.0, 4.0)?.max(0.5);
    let shown = Card {
        kind,
        model_style,
        tone: chosen.tone,
        content: &content,
        layout: Layout::new(settings.card_size, content.level.is_some(), look.text_percent as f32 / 100.0),
        skin: Skin::new(settings.card_style, &look),
        font: &look.font,
        scale,
    };
    let time = number("--time", &args.time, card::anim::FINAL, 60.0)?;
    card::picture::save(&shown, time, out.as_ref()).map_err(|e| format!("the picture cannot be made: {e}"))
}

/// Undoes what is outside our folder. Safe to run any number of times.
fn uninstall() -> ExitCode {
    if !instance::end_running() {
        // rustyfiles ends what is left in the folder itself.
        log::warn!("the running instance did not end in time");
    }
    if autostart::remove(autostart::name()) {
        log::info!("uninstall: done");
        ExitCode::SUCCESS
    } else {
        log::error!("uninstall: the startup entry is still there");
        ExitCode::FAILURE
    }
}

/// Makes the hidden main window and handles messages until it is closed.
fn run(look_path: Option<PathBuf>, with_settings: bool) -> windows::core::Result<()> {
    // SAFETY: a constant name.
    TASKBAR.store(unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) }, Ordering::Relaxed);
    // SAFETY: the class name is a constant, the window procedure has the right signature and lives as long as the program.
    let hwnd = unsafe {
        let module = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(main_proc), hInstance: module, lpszClassName: instance::CLASS, ..Default::default() });
        // A hidden top-level window and not a message-only one, which would not be told of changed system settings.
        CreateWindowExW(WS_EX_TOOLWINDOW, instance::CLASS, w!("RustyPop"), WS_POPUP, 0, 0, 0, 0, None, None, Some(module), None)?
    };
    if let Some(path) = look_path {
        let window = hwnd.0 as isize;
        look::watch(&path, move || {
            // SAFETY: posting to a window that is gone fails and does nothing.
            let _ = unsafe { PostMessageW(Some(HWND(window as *mut _)), WM_LOOK_CHANGED, WPARAM(0), LPARAM(0)) };
        });
    }
    let window = hwnd.0 as isize;
    if let Some(note) = instance::installed_note() {
        look::watch(&note, move || {
            // SAFETY: posting to a window that is gone fails and does nothing.
            let _ = unsafe { PostMessageW(Some(HWND(window as *mut _)), WM_UPDATED, WPARAM(0), LPARAM(0)) };
        });
    }
    with_app(|a| a.refresh_nap());
    let detector = devices::start(move |events| {
        // Also without events: the list in the settings has changed.
        cards::add(events);
        // SAFETY: posting to a window that is gone fails and does nothing.
        let _ = unsafe { PostMessageW(Some(HWND(window as *mut _)), WM_DEVICES, WPARAM(0), LPARAM(0)) };
    });
    match detector {
        Ok(d) => with_app(|a| a.detector = Some(d)),
        Err(e) => log::error!("devices cannot be watched: {e}"),
    }
    with_app(|a| a.refresh_tray(hwnd));
    if with_settings {
        open_settings(hwnd);
    }
    let mut msg = MSG::default();
    // SAFETY: `msg` outlives the calls. GetMessageW gives 0 at WM_QUIT and -1 on an error.
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    let mut panel = None;
    with_app(|a| (panel, a.tray) = (a.panel.take(), None));
    if let Some(p) = panel {
        p.close();
    }
    Ok(())
}

fn with_app(f: impl FnOnce(&mut App)) {
    APP.with(|a| {
        // A message that arrives inside another one's handling finds it borrowed and is dropped.
        if let Ok(mut a) = a.try_borrow_mut()
            && let Some(app) = a.as_mut()
        {
            f(app);
        }
    });
}

fn open_settings(hwnd: HWND) {
    let window = hwnd.0 as isize;
    with_app(|a| {
        if let Some(p) = &mut a.panel
            && p.is_open()
        {
            return p.bring_forward();
        }
        let ask = move |what| {
            ASKED.lock().unwrap_or_else(|e| e.into_inner()).push(what);
            // SAFETY: posting to a window that is gone fails and does nothing.
            let _ = unsafe { PostMessageW(Some(HWND(window as *mut _)), WM_ASKED, WPARAM(0), LPARAM(0)) };
        };
        match child::Panel::open(&a.look, a.lang(), ask) {
            Ok(p) => a.panel = Some(p),
            Err(e) => log::error!("the settings cannot be opened: {e}"),
        }
    });
}

/// What the settings and the tray ask for.
static ASKED: Mutex<Vec<settings::Ask>> = Mutex::new(vec![]);

/// The tray's demo shows another device each time.
fn next_demo() {
    with_app(|a| {
        const ORDER: [Kind; 6] = [Kind::Buds, Kind::Gamepad, Kind::Usb, Kind::Phone, Kind::Keyboard, Kind::Watch];
        ASKED.lock().unwrap_or_else(|e| e.into_inner()).push(settings::Ask::Demo(ORDER[a.demo % ORDER.len()], None));
        a.demo += 1;
    });
}

/// Shows what was asked for and what waits. A card has its own message loop, in which this can be called again: the first call then shows
/// what is new.
fn show_cards() {
    thread_local! {
        static SHOWING: Cell<bool> = const { Cell::new(false) };
    }
    if SHOWING.replace(true) {
        return;
    }
    // The app is not held while a card is on the screen: the look may change meanwhile.
    let mut file = None;
    with_app(|a| file.clone_from(&a.settings));
    let look = || {
        let mut now = None;
        with_app(|a| now = Some((a.look.clone(), a.lang())));
        now.unwrap_or_else(|| (Look::of_windows(None), Lang::choose(None, None, None)))
    };
    // Its process ends with the last card.
    let mut stage = child::Stage::default();
    // Of several demos asked for while a card was on the screen only the last is still wanted.
    // The list must not stay locked while the card is on the screen: more can be asked for then.
    let last = || ASKED.lock().unwrap_or_else(|e| e.into_inner()).drain(..).next_back();
    while let Some(ask) = last() {
        let (look, lang) = look();
        match ask {
            settings::Ask::Demo(kind, key) => cards::show_demo(&mut stage, kind, key.as_deref(), file.as_deref(), &look, lang),
            // Done as they came.
            settings::Ask::Language | settings::Ask::Tray | settings::Ask::Nap | settings::Ask::Quit => {}
            settings::Ask::Place => {
                if let Some(Err(e)) = file.as_deref().map(|f| cards::place(&mut stage, f, &look, lang)) {
                    log::error!("{e}");
                }
                with_app(|a| a.panel.iter_mut().for_each(child::Panel::file_changed));
            }
        }
    }
    cards::show_waiting(&mut stage, file.as_deref(), &look);
    SHOWING.set(false);
}

fn on_tray(hwnd: HWND, event: u32) {
    let command = match event {
        // A click, or Enter on the icon.
        NIN_SELECT | NIN_KEYSELECT => Some(tray::Command::Settings),
        WM_CONTEXTMENU => {
            let mut lang = Lang::ENGLISH;
            with_app(|a| lang = a.lang());
            tray::menu(hwnd, lang)
        }
        _ => None,
    };
    match command {
        Some(tray::Command::Demo) => {
            next_demo();
            show_cards();
        }
        Some(tray::Command::PauseHour) => cards::pause(Some(Some(Duration::from_secs(3600)))),
        Some(tray::Command::Pause) => cards::pause(Some(None)),
        Some(tray::Command::Resume) => cards::pause(None),
        Some(tray::Command::Settings) => open_settings(hwnd),
        // SAFETY: our own window, on its own thread.
        Some(tray::Command::Quit) => drop(unsafe { DestroyWindow(hwnd) }),
        None => {}
    }
}

extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        // The taskbar was started again and has forgotten the icon.
        _ if msg != 0 && msg == TASKBAR.load(Ordering::Relaxed) => with_app(|a| a.tray.iter().for_each(tray::Tray::add)),
        instance::WM_OPEN_SETTINGS => {
            log::info!("asked to open the settings");
            open_settings(hwnd);
        }
        WM_TRAY => on_tray(hwnd, lp.0 as u32 & 0xffff),
        WM_ASKED => {
            let (mut language, mut tray, mut nap, mut quit) = (false, false, false, false);
            ASKED.lock().unwrap_or_else(|e| e.into_inner()).retain(|a| {
                match a {
                    settings::Ask::Language => language = true,
                    settings::Ask::Tray => tray = true,
                    settings::Ask::Nap => nap = true,
                    settings::Ask::Quit => quit = true,
                    _ => return true,
                }
                false
            });
            if quit {
                // SAFETY: our own window, on its own thread.
                let _ = unsafe { DestroyWindow(hwnd) };
                return LRESULT(0);
            }
            if language {
                with_app(App::refresh_language);
            }
            if nap {
                with_app(|a| a.refresh_nap());
            }
            if tray {
                with_app(|a| a.refresh_tray(hwnd));
            }
            show_cards();
        }
        WM_UPDATED => with_app(App::give_way),
        WM_LOOK_CHANGED | WM_SETTINGCHANGE => with_app(App::refresh_look),
        WM_DEVICES => {
            with_app(|a| a.panel.iter_mut().for_each(child::Panel::devices_changed));
            show_cards();
        }
        // Windows says it to every window. The rest of what it says so, the detector hears by itself.
        WM_DEVICECHANGE if matches!(wp.0 as u32, DBT_DEVICEARRIVAL | DBT_DEVICEREMOVECOMPLETE) => {
            with_app(|a| a.detector.iter().for_each(devices::Detector::volumes_changed));
            return LRESULT(1);
        }
        WM_POWERBROADCAST => {
            match wp.0 as u32 {
                PBT_APMSUSPEND => with_app(|a| a.detector.iter().for_each(devices::Detector::suspending)),
                PBT_APMRESUMEAUTOMATIC => with_app(|a| a.detector.iter().for_each(devices::Detector::resumed)),
                _ => {}
            }
            return LRESULT(1);
        }
        // SAFETY: our own window, on its own thread.
        WM_CLOSE => drop(unsafe { DestroyWindow(hwnd) }),
        // SAFETY: ends this thread's message loop.
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        // SAFETY: the arguments are the ones we were called with.
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}
